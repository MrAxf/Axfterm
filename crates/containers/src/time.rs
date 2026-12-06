//! Fechas RFC 3339 de `docker inspect` sin dependencias de calendario.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `2024-05-01T10:20:30.123456789Z` o con desfase (`+02:00`). Docker usa
/// `0001-01-01T00:00:00Z` para «nunca»: devuelve `None` antes de 1970.
pub fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    let text = text.trim();
    let (date, rest) = text.split_once(['T', 't', ' '])?;
    let mut date_parts = date.splitn(3, '-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: u32 = date_parts.next()?.parse().ok()?;
    let day: u32 = date_parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    // Hora, fracción opcional y zona.
    let zone_start = rest
        .char_indices()
        .skip(8)
        .find(|(_, c)| matches!(c, 'Z' | 'z' | '+' | '-'))
        .map(|(index, _)| index)
        .unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(zone_start);
    let (hms, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut hms_parts = hms.splitn(3, ':');
    let hour: i64 = hms_parts.next()?.parse().ok()?;
    let minute: i64 = hms_parts.next()?.parse().ok()?;
    let second: i64 = hms_parts.next()?.parse().ok()?;
    let nanos = parse_fraction(fraction)?;
    let offset = parse_offset(zone)?;

    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset;
    let seconds = u64::try_from(seconds).ok()?;
    Some(UNIX_EPOCH + Duration::new(seconds, nanos))
}

fn parse_fraction(fraction: &str) -> Option<u32> {
    if fraction.is_empty() {
        return Some(0);
    }
    if !fraction.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits: String = fraction
        .chars()
        .chain(std::iter::repeat('0'))
        .take(9)
        .collect();
    digits.parse().ok()
}

/// Desfase en segundos respecto a UTC.
fn parse_offset(zone: &str) -> Option<i64> {
    match zone {
        "" | "Z" | "z" => Some(0),
        _ => {
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            let (hours, minutes) = zone
                .get(1..)?
                .split_once(':')
                .unwrap_or((zone.get(1..3)?, zone.get(3..)?));
            let hours: i64 = hours.parse().ok()?;
            let minutes: i64 = if minutes.is_empty() {
                0
            } else {
                minutes.parse().ok()?
            };
            Some(sign * (hours * 3600 + minutes * 60))
        }
    }
}

/// Días desde 1970-01-01 (algoritmo de Howard Hinnant).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(time: SystemTime) -> u64 {
        time.duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    #[test]
    fn parses_docker_and_podman_formats() {
        let docker = parse_rfc3339("2024-05-01T10:20:30.123456789Z");
        assert_eq!(docker.map(secs), Some(1_714_558_830));
        // `SystemTime` en Windows tiene resolución de 100 ns.
        assert_eq!(
            docker
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.subsec_millis()),
            Some(123)
        );
        let podman = parse_rfc3339("2024-05-01T12:20:30.5+02:00");
        assert_eq!(podman.map(secs), Some(1_714_558_830));
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z").map(secs), Some(0));
        assert_eq!(
            parse_rfc3339("2000-02-29T00:00:00-0100").map(secs),
            Some(951_786_000)
        );
    }

    #[test]
    fn rejects_garbage_and_zero_time() {
        assert_eq!(parse_rfc3339("0001-01-01T00:00:00Z"), None);
        assert_eq!(parse_rfc3339("ayer"), None);
        assert_eq!(parse_rfc3339("2024-13-01T00:00:00Z"), None);
    }
}
