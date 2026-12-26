use std::sync::mpsc::Receiver;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::protocol::{Event, OsShockerInfo, emit};

const USER_AGENT: &str = "BootyBangBuzzMod/0.1.0 (PengVIn mod)";

pub enum OsCmd {
    Fetch {
        base_url: String,
        token: String,
    },
    Control {
        base_url: String,
        token: String,
        shocker_ids: Vec<String>,
        kind: String,
        intensity: u8,
        duration_ms: u32,
        tag: String,
    },
    Shutdown,
}

#[derive(Deserialize)]
struct OwnResponse {
    #[serde(default)]
    data: Vec<OwnHub>,
}

#[derive(Deserialize)]
struct OwnHub {
    #[serde(default)]
    name: String,
    #[serde(default)]
    shockers: Vec<OwnShocker>,
}

#[derive(Deserialize, Default)]
struct OwnPermissions {
    #[serde(default = "default_true")]
    vibrate: bool,
    #[serde(default = "default_true")]
    sound: bool,
    #[serde(default = "default_true")]
    shock: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct OwnShocker {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default, alias = "isPaused")]
    paused: bool,
    #[serde(default)]
    permissions: OwnPermissions,
}

fn normalize_base(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        "https://api.openshock.app".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn run(rx: Receiver<OsCmd>) {
    // Disable idle keep-alive pooling so Cloudflare doesn't stall a request on a
    // half-closed idle socket and bunch up queued commands.
    let config = ureq::Agent::config_builder()
        .max_idle_connections(0)
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(Duration::from_secs(6)))
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::new_with_config(config);

    while let Ok(first) = rx.recv() {
        // Coalesce any commands that piled up while an HTTP request was in flight so
        // rapid hits do not cancel each other back-to-back on the collar.
        let mut latest_fetch: Option<(String, String)> = None;
        let mut latest_control: Option<OsCmd> = None;
        let mut should_exit = false;

        let mut next = Some(first);
        while let Some(cmd) = next {
            match cmd {
                OsCmd::Shutdown => {
                    should_exit = true;
                    break;
                }
                OsCmd::Fetch { base_url, token } => latest_fetch = Some((base_url, token)),
                ctrl @ OsCmd::Control { .. } => {
                    // Keep death/test over hit if both arrive during the same burst.
                    let replace = !matches!(
                        (&latest_control, &ctrl),
                        (
                            Some(OsCmd::Control { tag: prev_tag, .. }),
                            OsCmd::Control { tag: new_tag, .. },
                        ) if prev_tag == "death" && new_tag == "hit"
                    );
                    if replace {
                        latest_control = Some(ctrl);
                    }
                }
            }
            next = rx.try_recv().ok();
        }
        if should_exit {
            break;
        }

        if let Some((base_url, token)) = latest_fetch {
            if token.trim().is_empty() {
                emit(&Event::OpenshockShockers {
                    ok: false,
                    shockers: Vec::new(),
                    error: Some("Missing OpenShock API token".into()),
                });
            } else {
                let url = format!("{}/1/shockers/own", normalize_base(&base_url));
                match agent
                    .get(&url)
                    .header("Open-Shock-Token", token.trim())
                    .header("User-Agent", USER_AGENT)
                    .call()
                {
                    Ok(mut resp) => {
                        let status = resp.status().as_u16();
                        let body = resp.body_mut().read_to_string().unwrap_or_default();
                        if (200..300).contains(&status) {
                            match serde_json::from_str::<OwnResponse>(&body) {
                                Ok(parsed) => {
                                    let mut shockers = Vec::new();
                                    for hub in parsed.data {
                                        for s in hub.shockers {
                                            shockers.push(OsShockerInfo {
                                                id: s.id,
                                                name: if s.name.is_empty() {
                                                    "Shocker".to_owned()
                                                } else {
                                                    s.name
                                                },
                                                hub_name: if hub.name.is_empty() {
                                                    "Hub".to_owned()
                                                } else {
                                                    hub.name.clone()
                                                },
                                                paused: s.paused,
                                                can_shock: s.permissions.shock,
                                                can_vibrate: s.permissions.vibrate,
                                                can_sound: s.permissions.sound,
                                            });
                                        }
                                    }
                                    eprintln!(
                                        "[INFO] [openshock] fetched {} shocker(s) (HTTP {status})",
                                        shockers.len()
                                    );
                                    emit(&Event::OpenshockShockers {
                                        ok: true,
                                        shockers,
                                        error: None,
                                    });
                                }
                                Err(e) => {
                                    eprintln!("[WARN] [openshock] /1/shockers/own parse error: {e}");
                                    emit(&Event::OpenshockShockers {
                                        ok: false,
                                        shockers: Vec::new(),
                                        error: Some(format!("Invalid OpenShock JSON: {e}")),
                                    });
                                }
                            }
                        } else {
                            let err_msg = format!("HTTP {status}: {}", body.trim());
                            eprintln!("[WARN] [openshock] /1/shockers/own failed: {err_msg}");
                            emit(&Event::OpenshockShockers {
                                ok: false,
                                shockers: Vec::new(),
                                error: Some(err_msg),
                            });
                        }
                    }
                    Err(e) => {
                        let err_msg = format!("Request error: {e}");
                        eprintln!("[WARN] [openshock] /1/shockers/own failed: {err_msg}");
                        emit(&Event::OpenshockShockers {
                            ok: false,
                            shockers: Vec::new(),
                            error: Some(err_msg),
                        });
                    }
                }
            }
        }

        if let Some(OsCmd::Control {
            base_url,
            token,
            shocker_ids,
            kind,
            intensity,
            duration_ms,
            tag,
        }) = latest_control
        {
            if token.trim().is_empty() {
                emit(&Event::OpenshockResult {
                    ok: false,
                    tag,
                    status: 0,
                    error: Some("Missing OpenShock API token".into()),
                });
                continue;
            }
            if shocker_ids.is_empty() {
                emit(&Event::OpenshockResult {
                    ok: false,
                    tag,
                    status: 0,
                    error: Some("No enabled shockers configured".into()),
                });
                continue;
            }

            let clamped_intensity = intensity.clamp(1, 100);
            let clamped_duration = duration_ms.clamp(300, 30_000);
            let action_type = match kind.as_str() {
                "Vibrate" | "Sound" | "Shock" => kind.as_str(),
                _ => "Shock",
            };
            let exclusive = tag != "hit";

            let shocks: Vec<_> = shocker_ids
                .iter()
                .map(|id| {
                    json!({
                        "id": id,
                        "type": action_type,
                        "intensity": clamped_intensity,
                        "duration": clamped_duration,
                        "exclusive": exclusive
                    })
                })
                .collect();

            let body = json!({
                "shocks": shocks,
                "customName": "Booty Bang Buzz Mod"
            });

            let url = format!("{}/2/shockers/control", normalize_base(&base_url));
            match agent
                .post(&url)
                .header("Open-Shock-Token", token.trim())
                .header("User-Agent", USER_AGENT)
                .send_json(&body)
            {
                Ok(mut resp) => {
                    let status = resp.status().as_u16();
                    let text = resp.body_mut().read_to_string().unwrap_or_default();
                    if (200..300).contains(&status) {
                        eprintln!(
                            "[INFO] [openshock] control {tag} ({action_type} {clamped_intensity}% {clamped_duration}ms) -> HTTP {status}"
                        );
                        emit(&Event::OpenshockResult {
                            ok: true,
                            tag,
                            status,
                            error: None,
                        });
                    } else {
                        let msg = format!("HTTP {status}: {}", text.trim());
                        eprintln!("[WARN] [openshock] control {tag} failed: {msg}");
                        emit(&Event::OpenshockResult {
                            ok: false,
                            tag,
                            status,
                            error: Some(msg),
                        });
                    }
                }
                Err(e) => {
                    let msg = format!("Request error: {e}");
                    eprintln!("[WARN] [openshock] control {tag} failed: {msg}");
                    emit(&Event::OpenshockResult {
                        ok: false,
                        tag,
                        status: 0,
                        error: Some(msg),
                    });
                }
            }
        }
    }
}
