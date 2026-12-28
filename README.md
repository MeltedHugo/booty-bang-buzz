# Booty Bang Buzz Mod

<p align="center">
  <img src="banner.jpg" alt="Booty Bang Buzz Mod" width="100%">
</p>

Native Linux PengVIn mod (`cdylib`) integrating event-driven **Buttplug.io** (via Intiface Central) and **OpenShock** feedback.

Everything is safely disarmed on game launch (`master_enabled = false`), while both **Buttplug.io** and **OpenShock** integrations start armed behind the Master gate so a single hotkey press activates feedback.

---

## Features

### 1. Event-Driven Buttplug.io Haptics
Instead of mirroring controller rumble, Booty Bang Buzz Mod detects specific in-game events and sends configurable vibration pulses to connected Buttplug.io devices over Intiface Central WebSockets (`ws://127.0.0.1:12345`):
- **Shooting a gun** — pulse intensity, duration, and cooldown
- **Landing a melee attack** — verified hit detection (`HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY` + melee target/combat state), so misses and gunshots do not false-trigger
- **Vehicle / car receiving damage** — fixed or damage-scaled intensity using entity, body, and engine health drops, with configurable threshold, duration, and cooldown
- **Player receiving damage** — fixed or damage-scaled intensity from health and armor loss
- **Player death** — dedicated intensity and duration on death
- **Global safety controls** — master intensity multiplier, minimum floor, maximum safety cap, per-device enable/disable toggles, auto-connect/auto-scan, and in-game connect/disconnect toasts

### 2. OpenShock Feedback
Trigger configurable OpenShock commands (`Shock`, `Vibrate`, or `Sound`) via the OpenShock REST API (`https://api.openshock.app`):
- **Player hit** — short pulse on damage, supporting **Damage Scaled** or **Fixed Intensity** modes, minimum damage threshold, armor hit tracking, script health reset filtering, and cooldown
- **Player death** — longer/stronger pulse when the player dies, with its own cooldown
- **Shocker management** — fetch owned shockers (`GET /1/shockers/own`), view hub/pause/permission state, add manual UUIDs, and toggle individual shockers cleanly

### 3. Startup Safety & Master Toggle
- On every game launch, `general.master_enabled` is forced to `false` (no toy or shocker can trigger until you arm Master).
- `buttplug.enabled` and `openshock.enabled` default to `true` (and persist your menu/config choices), so toggling **Master** ON immediately activates your configured integrations.
- Toggling Master shows an in-game toast notification.

---

## Default Controls & Hotkeys

Hotkeys can be rebound in **PengVIn → Settings → Mods → Hotkeys**:

| Action | Default Binding | Notes |
| --- | --- | --- |
| **Open / Close Menu** | `]` (`RightBracket`) | Opens the in-game overlay menu |
| **Master Toggle** | `[` (`LeftBracket`) | Arms/disarms Buttplug.io and OpenShock outputs and displays a toast |

### In-Menu Navigation
- `Up / Down` (or `D-Pad Up / Down`, `Mouse`): Select option
- `Left / Right` (hold `Shift` for 5× step): Adjust sliders & choices
- `Enter / Space` (or `A`, `Left Click`): Toggle / edit text / trigger button
- `Q / E` (or `LB / RB`, click tab): Switch tabs (`Overview`, `Buttplug.io`, `OpenShock`, `General & Hotkeys`)
- `Ctrl + V` (while editing text): Paste from Linux clipboard (`wl-paste`, `xclip`, or `xsel`)
- `Esc` (or `B`): Cancel text edit or close menu

---

## Configuration (`booty-bang-buzz-mod.toml`)

Booty Bang Buzz Mod stores settings in your PengVIn mod data directory (typically `~/.local/share/PengVIn/mods/.pengvin/data/booty-bang-buzz-mod/booty-bang-buzz-mod.toml`).

- Changes made in the in-game menu save automatically to `booty-bang-buzz-mod.toml` (except `general.master_enabled`, which always starts `false` when the game launches).
- Edits made directly to `booty-bang-buzz-mod.toml` on disk reload live within ~1 second while the game is running.

Minimal example:

```toml
[general]
master_enabled = false
show_hud_indicator = false
toast_notifications = true
log_events = false
menu_scale = 1.0

[buttplug]
enabled = true
server_url = "ws://127.0.0.1:12345"
auto_connect = true
auto_scan = true
max_intensity = 1.0
shoot_enabled = true
melee_enabled = true
vehicle_damage_enabled = true
player_damage_enabled = true
player_death_enabled = true

[openshock]
enabled = true
base_url = "https://api.openshock.app"
api_token = ""
command_type = "shock"
shock_on_hit = true
shock_on_death = true
```

> **Note:** Your `api_token` is stored only in your local `booty-bang-buzz-mod.toml`. Network access (`network = true` in `mod.toml`) is handled by the bundled companion binary strictly for your configured Intiface WebSocket URL and OpenShock API endpoint.

---

## Prebuilt Release & Local Installation

Prerequisites:
- **Intiface Central** listening on `ws://127.0.0.1:12345` for Buttplug.io — see the [Intiface Central Documentation](https://intiface.com/docs/intiface-central/)
- An **OpenShock API token** generated under **Settings → API Tokens** at [openshock.app](https://openshock.app/) — see the [OpenShock Documentation](https://wiki.openshock.org/) and [OpenShock API Reference](https://api.openshock.app/scalar/viewer/)

### Prebuilt Release (`linux-x86_64`)

Download `booty-bang-buzz-mod-<version>-linux-x86_64.tar.gz` from [GitHub Releases](https://github.com/MeltedHugo/booty-bang-buzz/releases) and extract it into your PengVIn mods directory:

```bash
mkdir -p ~/.local/share/PengVIn/mods
tar -xzf booty-bang-buzz-mod-0.1.0-linux-x86_64.tar.gz -C ~/.local/share/PengVIn/mods
```

### Building from Source

Requires the Rust toolchain specified in [`rust-toolchain.toml`](rust-toolchain.toml).

Build and install into `~/.local/share/PengVIn/mods/booty-bang-buzz-mod/`:

```bash
./install-local.sh
```

> **Important:** Packaged [`mod.toml`](mod.toml) ships with `enabled = false`. Enable **Booty Bang Buzz Mod** in the PengVIn launcher before starting the title.

### Running Tests & Lint Checks

```bash
cargo build --release --locked
cargo test --release --locked
cargo clippy --all-targets -- -D warnings
cargo clippy --manifest-path crates/companion/Cargo.toml --locked --all-targets -- -D warnings
```

---

## Documentation & Links

- [Intiface Central Documentation](https://intiface.com/docs/intiface-central/)
- [OpenShock Dashboard (API Token Generation: Settings → API Tokens)](https://openshock.app/)
- [OpenShock Documentation & Wiki](https://wiki.openshock.org/)
- [OpenShock API Reference](https://api.openshock.app/scalar/viewer/)

---

## Author & License

Created by **Ember**. Licensed under the MIT License — see [`LICENSE`](LICENSE).
