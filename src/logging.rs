//! Timestamped logging helpers wrapping `Host::log`.

use std::time::{SystemTime, UNIX_EPOCH};

use pengvin_mod::{Host, LogLevel};

/// Formats a `UNIX_EPOCH` duration as `YYYY-MM-DD HH:MM:SS.mmmZ` (UTC).
pub fn format_utc_timestamp(secs_since_epoch: u64, millis: u32) -> String {
    let days = (secs_since_epoch / 86_400) as i64;
    let rem = secs_since_epoch % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{min:02}:{sec:02}.{:03}Z",
        millis % 1000
    )
}

fn current_timestamp() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format_utc_timestamp(dur.as_secs(), dur.subsec_millis())
}

// Howard Hinnant's civil-from-days conversion (days relative to 1970-01-01).
const fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

pub fn log(host: Host, level: LogLevel, msg: &str) {
    let ts = current_timestamp();
    host.log(level, &format!("[{ts}] {msg}"));
}

pub fn info(host: Host, msg: &str) {
    log(host, LogLevel::Info, msg);
}

pub fn warn(host: Host, msg: &str) {
    log(host, LogLevel::Warn, msg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_timestamp_formatting_matches_known_dates() {
        assert_eq!(format_utc_timestamp(0, 0), "1970-01-01 00:00:00.000Z");
        // 2026-12-26 11:28:41.123Z = 1798284521s
        assert_eq!(
            format_utc_timestamp(1_798_284_521, 123),
            "2026-12-26 11:28:41.123Z"
        );
    }
}
