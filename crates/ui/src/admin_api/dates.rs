/// Parse the UTC RFC 3339 timestamps the backend emits into milliseconds since
/// the Unix epoch.
///
/// This is used only to derive a display label, so anything not fully
/// understood returns `None` and the caller falls back to the server-reported
/// status instead of guessing. It never participates in an authorization
/// decision.
pub fn parse_rfc3339_millis(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    let separators = (
        bytes[4] == b'-',
        bytes[7] == b'-',
        bytes[10] == b'T' || bytes[10] == b't',
        bytes[13] == b':',
        bytes[16] == b':',
    );
    if separators != (true, true, true, true, true) {
        return None;
    }
    let year = fixed_digits(bytes, 0, 4)?;
    let month = fixed_digits(bytes, 5, 7)?;
    let day = fixed_digits(bytes, 8, 10)?;
    let hour = fixed_digits(bytes, 11, 13)?;
    let minute = fixed_digits(bytes, 14, 16)?;
    let second = fixed_digits(bytes, 17, 19)?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }

    let rest = &value[19..];
    let (fraction, offset) = split_fraction_and_offset(rest)?;
    let offset_minutes = offset_minutes(offset)?;

    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1_000 + fraction)
}

fn fixed_digits(bytes: &[u8], start: usize, end: usize) -> Option<i64> {
    let slice = bytes.get(start..end)?;
    if !slice.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut value: i64 = 0;
    for byte in slice {
        value = value * 10 + i64::from(byte - b'0');
    }
    Some(value)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days between 1970-01-01 and the given civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date `days` days after 1970-01-01, as `(year, month, day)`.
///
/// The inverse of [`days_from_civil`], by the same algorithm: shifting an
/// instant by whole days has to come back to a calendar date, and a timezone
/// shift crosses a day boundary routinely.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = shifted_month + if shifted_month < 10 { 3 } else { -9 };
    (year + i64::from(month <= 2), month, day)
}

fn split_fraction_and_offset(rest: &str) -> Option<(i64, &str)> {
    if let Some(fraction) = rest.strip_prefix('.') {
        let offset_at = fraction.find(['Z', 'z', '+', '-'])?;
        let digits = &fraction[..offset_at];
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let mut millis: i64 = 0;
        for byte in digits.bytes().take(3) {
            millis = millis * 10 + i64::from(byte - b'0');
        }
        for _ in digits.len().min(3)..3 {
            millis *= 10;
        }
        Some((millis, &fraction[offset_at..]))
    } else {
        Some((0, rest))
    }
}

fn offset_minutes(offset: &str) -> Option<i64> {
    if offset.len() == 1 && (offset == "Z" || offset == "z") {
        return Some(0);
    }
    let bytes = offset.as_bytes();
    if bytes.len() != 6 {
        return None;
    }
    let sign = match bytes[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    if bytes[3] != b':' {
        return None;
    }
    let hours = fixed_digits(bytes, 1, 3)?;
    let minutes = fixed_digits(bytes, 4, 6)?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 60 + minutes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn civil_from_days_inverts_days_from_civil() {
        // `local_timestamp` reaches `civil_from_days` only indirectly, and an
        // off-by-one there would shift a timestamp by a whole day at exactly
        // the boundaries — so the inverse is pinned directly.
        for (year, month, day) in [
            (1970, 1, 1),
            (1969, 12, 31),
            (2000, 3, 1),  // a leap day, and the century rule
            (2028, 2, 29), // a leap day in a leap-century-adjacent year
            (2100, 1, 1),  // 2100 is not a leap year: 100 divides it, 400 does not
            (2026, 10, 2),
        ] {
            let days = days_from_civil(year, month, day);
            assert_eq!(
                civil_from_days(days),
                (year, month, day),
                "round-trip failed for {year}-{month}-{day} ({days} days)"
            );
        }
    }

    #[test]
    fn civil_from_days_agrees_with_the_forward_direction_over_a_year() {
        // A dense sweep across two years, so a wrong month length cannot hide
        // behind a single lucky boundary. Walking the calendar is the point:
        // it is what a timestamp shift actually does.
        //
        // The month walk is bounded by construction — `days_in_month` answers 0
        // past December, and an unbounded loop against a 0 would never
        // terminate.
        for (year, last_day) in [(2026, 365), (2028, 366)] {
            // `day_of_year` is a zero-based index, so the last real day is
            // `last_day - 1`; including `last_day` itself would ask for a day
            // that does not exist and walk past December.
            for day_of_year in 0..last_day {
                let mut remaining = day_of_year;
                let mut month = 1;
                while month <= 12 && remaining >= days_in_month(year, month) {
                    remaining -= days_in_month(year, month);
                    month += 1;
                }
                assert!(
                    month <= 12,
                    "day {day_of_year} of {year} walked past December"
                );
                let days = days_from_civil(year, month, remaining + 1);
                assert_eq!(
                    civil_from_days(days),
                    (year, month, remaining + 1),
                    "sweep failed at {year} day {day_of_year}"
                );
            }
        }
    }

    #[test]
    fn rfc3339_parser_accepts_the_backend_format() {
        assert_eq!(parse_rfc3339_millis("1970-01-01T00:00:00+00:00"), Some(0));
        assert_eq!(parse_rfc3339_millis("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_millis("2026-09-19T09:00:00+00:00"),
            Some(1_789_808_400_000)
        );
        assert_eq!(
            parse_rfc3339_millis("2026-09-19T10:00:00.250+00:00"),
            Some(1_789_812_000_250)
        );
        // Offsets are honoured.
        assert_eq!(
            parse_rfc3339_millis("2026-09-19T11:00:00+02:00"),
            Some(1_789_808_400_000)
        );
        // Leap day in a leap year.
        assert!(parse_rfc3339_millis("2028-02-29T00:00:00Z").is_some());
    }

    #[test]
    fn rfc3339_parser_rejects_malformed_input() {
        for value in [
            "",
            "not a date",
            "2026-09-19",
            "2026-09-19T09:00:00",
            "2026-13-01T00:00:00Z",
            "2026-02-30T00:00:00Z",
            "2026-09-19T25:00:00Z",
            "2026-09-19T09:61:00Z",
            "2026-09-19T09:00:00+25:00",
            "2026-09-19T09:00:00.Z",
        ] {
            assert_eq!(parse_rfc3339_millis(value), None, "value: {value}");
        }
        assert!(parse_rfc3339_millis("2027-02-29T00:00:00Z").is_none());
    }
}
