//! ISO-8601 / RFC3339 helpers for MCP time filters.

use std::time::{SystemTime, UNIX_EPOCH};

/// Parse ISO-8601 timestamps like `2026-03-11T10:00:00Z` or with fractional seconds.
pub fn parse_iso_to_ns(s: &str) -> Result<i64, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("empty timestamp".into());
    }

    // Allow plain unix seconds / nanos as digits.
    if s.chars().all(|c| c.is_ascii_digit()) {
        let n: i64 = s
            .parse()
            .map_err(|e| format!("invalid integer timestamp: {e}"))?;
        // Heuristic: values that look like seconds (< year 2100 in seconds)
        if n < 10_000_000_000 {
            return Ok(n.saturating_mul(1_000_000_000));
        }
        return Ok(n);
    }

    let normalized = s.replace('Z', "+00:00");
    // Split datetime and offset
    let (datetime, offset_secs) = split_offset(&normalized)?;
    let (date, time) = datetime
        .split_once('T')
        .or_else(|| datetime.split_once(' '))
        .ok_or_else(|| format!("expected ISO datetime, got '{s}'"))?;

    let mut date_parts = date.split('-');
    let year: i32 = parse_part(date_parts.next(), "year")?;
    let month: u32 = parse_part(date_parts.next(), "month")?;
    let day: u32 = parse_part(date_parts.next(), "day")?;

    let mut time_parts = time.split(':');
    let hour: u32 = parse_part(time_parts.next(), "hour")?;
    let minute: u32 = parse_part(time_parts.next(), "minute")?;
    let sec_raw = time_parts.next().unwrap_or("0");
    let (sec_str, frac) = match sec_raw.split_once('.') {
        Some((a, b)) => (a, b),
        None => (sec_raw, ""),
    };
    let second: u32 = sec_str
        .parse()
        .map_err(|_| format!("invalid second '{sec_str}'"))?;
    let nanos_frac = frac_to_nanos(frac)?;

    let days = days_from_civil(year, month, day)?;
    let day_secs = (days as i64)
        .saturating_mul(86_400)
        .saturating_add(hour as i64 * 3600)
        .saturating_add(minute as i64 * 60)
        .saturating_add(second as i64);
    // civil days are since 1970-01-01 already in days_from_civil
    let unix_secs = day_secs.saturating_sub(offset_secs);
    Ok(unix_secs
        .saturating_mul(1_000_000_000)
        .saturating_add(nanos_frac))
}

fn parse_part<T: std::str::FromStr>(part: Option<&str>, name: &str) -> Result<T, String> {
    part.ok_or_else(|| format!("missing {name}"))?
        .parse()
        .map_err(|_| format!("invalid {name}"))
}

fn frac_to_nanos(frac: &str) -> Result<i64, String> {
    if frac.is_empty() {
        return Ok(0);
    }
    if frac.len() > 9 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return Err("invalid fractional seconds".into());
    }
    let mut s = frac.to_string();
    while s.len() < 9 {
        s.push('0');
    }
    s.parse()
        .map_err(|e| format!("invalid fractional seconds: {e}"))
}

fn split_offset(s: &str) -> Result<(&str, i64), String> {
    if let Some(idx) = s.rfind('+') {
        if idx > 10 {
            let (dt, off) = s.split_at(idx);
            return Ok((dt, parse_offset(off)?));
        }
    }
    if let Some(idx) = s.rfind('-') {
        // Distinguish date dashes from timezone: timezone is near the end (HH:MM)
        if idx > 10 && s[idx..].contains(':') {
            let (dt, off) = s.split_at(idx);
            return Ok((dt, parse_offset(off)?));
        }
    }
    Ok((s, 0))
}

fn parse_offset(off: &str) -> Result<i64, String> {
    let sign = if off.starts_with('-') {
        -1i64
    } else if off.starts_with('+') {
        1i64
    } else {
        return Err(format!("invalid timezone offset '{off}'"));
    };
    let body = &off[1..];
    let (h, m) = if let Some((a, b)) = body.split_once(':') {
        (a, b)
    } else if body.len() == 4 {
        (&body[..2], &body[2..])
    } else {
        return Err(format!("invalid timezone offset '{off}'"));
    };
    let hours: i64 = h.parse().map_err(|_| "bad offset hours".to_string())?;
    let mins: i64 = m.parse().map_err(|_| "bad offset minutes".to_string())?;
    Ok(sign * (hours * 3600 + mins * 60))
}

/// Days since Unix epoch for a civil date (Howard Hinnant algorithm).
fn days_from_civil(year: i32, month: u32, day: u32) -> Result<i32, String> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err("invalid date".into());
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok(era * 146097 + doe as i32 - 719468)
}

pub fn now_ns() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

pub fn default_from_ns(lookback_secs: i64) -> i64 {
    now_ns().saturating_sub(lookback_secs.saturating_mul(1_000_000_000))
}

pub fn resolve_time_window(
    start: Option<&str>,
    end: Option<&str>,
    default_lookback_secs: i64,
) -> Result<(Option<i64>, Option<i64>), String> {
    let to_ns = match end {
        Some(s) if !s.trim().is_empty() => Some(parse_iso_to_ns(s)?),
        _ => Some(now_ns()),
    };
    let from_ns = match start {
        Some(s) if !s.trim().is_empty() => Some(parse_iso_to_ns(s)?),
        _ => Some(default_from_ns(default_lookback_secs)),
    };
    Ok((from_ns, to_ns))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_zulu() {
        let ns = parse_iso_to_ns("2020-01-01T00:00:00Z").unwrap();
        assert_eq!(ns, 1_577_836_800_000_000_000);
    }
}
