//! The daemon's clock.

/// Now, as the RFC 3339 UTC timestamp with milliseconds every PDO record uses
/// (`2026-09-26T18:09:16.123Z`).
pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The instant an RFC 3339 timestamp names, or `None` when it is not one.
pub fn parse_iso(ts: &str) -> Option<std::time::SystemTime> {
    let at = chrono::DateTime::parse_from_rfc3339(ts).ok()?;
    Some(at.with_timezone(&chrono::Utc).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timestamp_reads_back_as_its_instant_whatever_its_offset() {
        let at = parse_iso("2026-12-07T11:50:05.491Z").expect("RFC 3339");
        assert_eq!(parse_iso("2026-12-07T12:50:05.491+01:00"), Some(at));
        assert!(parse_iso("2026-12-07T11:50:05.492Z").unwrap() > at);
        assert_eq!(parse_iso("yesterday"), None);
    }

    #[test]
    fn is_rfc3339_utc_with_milliseconds() {
        let now = now_iso();
        let parsed = chrono::DateTime::parse_from_rfc3339(&now).expect("RFC 3339");
        assert_eq!(parsed.offset().local_minus_utc(), 0);
        assert!(now.ends_with('Z'), "{now}");
        // `YYYY-MM-DDTHH:MM:SS.mmmZ`
        assert_eq!(now.len(), 24, "{now}");
    }
}
