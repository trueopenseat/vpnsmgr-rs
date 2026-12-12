//! Display formatting for numbers, durations and dates.

use softether_api::Dt;
use std::time::Duration;

/// `0 B`, `1.5 KiB`, `12.3 MiB` (base 1024).
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", UNITS[i])
}

/// `3d 4h 5m`, `5m 2s`, `42s`.
pub fn duration(d: Duration) -> String {
    let s = d.as_secs();
    let (days, h, m, sec) = (s / 86400, s / 3600 % 24, s / 60 % 60, s % 60);
    if days > 0 {
        format!("{days}d {h}h {m}m")
    } else if s >= 3600 {
        format!("{h}h {m}m")
    } else if s >= 60 {
        format!("{m}m {sec}s")
    } else {
        format!("{sec}s")
    }
}

/// `YYYY-MM-DD HH:MM:SS`, or `—` when empty or unparseable.
pub fn dt(d: &Dt) -> String {
    match d.to_datetime() {
        // The server reports "never" as the Unix epoch or year 1.
        Some(t) if t.and_utc().timestamp() > 86400 => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        _ => "—".into(),
    }
}

/// Thousands separators: `1234567` → `1,234,567`.
pub fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_format() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1536), "1.5 KiB");
        assert_eq!(bytes(12_900_000), "12.3 MiB");
        assert_eq!(bytes(5 * 1024 * 1024 * 1024 * 1024), "5.0 TiB");
    }

    #[test]
    fn duration_format() {
        assert_eq!(duration(Duration::from_secs(42)), "42s");
        assert_eq!(duration(Duration::from_secs(302)), "5m 2s");
        assert_eq!(
            duration(Duration::from_secs(3 * 86400 + 4 * 3600 + 5 * 60 + 9)),
            "3d 4h 5m"
        );
        assert_eq!(duration(Duration::from_secs(3600)), "1h 0m");
    }

    #[test]
    fn dt_format() {
        assert_eq!(dt(&Dt("".into())), "—");
        assert_eq!(dt(&Dt("garbage".into())), "—");
        assert_eq!(
            dt(&Dt("2024-08-01T12:24:36.123".into())),
            "2024-08-01 12:24:36"
        );
    }

    #[test]
    fn count_format() {
        assert_eq!(count(0), "0");
        assert_eq!(count(1234567), "1,234,567");
    }
}
