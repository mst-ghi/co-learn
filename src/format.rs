//! Locale/time formatting, natural sort, and pure date bucketing helpers.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, SecondsFormat, Utc, Weekday};
use std::cmp::Ordering;
use unicode_normalization::UnicodeNormalization;

pub fn now_utc() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn date_key_local(dt: &DateTime<Local>) -> String {
    dt.format("%Y-%m-%d").to_string()
}

pub fn today_local_date_key() -> String {
    date_key_local(&Local::now())
}

pub fn parse_date_key(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

pub fn format_date_english(date_key: &str) -> String {
    match parse_date_key(date_key) {
        Some(date) => date.format("%b %-d, %Y").to_string(),
        None => date_key.to_string(),
    }
}

pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0m".to_string();
    }
    let total = seconds.round() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        if minutes > 0 {
            format!("{hours}h {minutes}m")
        } else {
            format!("{hours}h")
        }
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{secs}s")
    }
}

pub fn format_clock(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "00:00".to_string();
    }
    let total = seconds.floor() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

pub fn format_clock_hms(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "00:00:00".to_string();
    }
    let total = seconds.floor() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    format!("{hours:02}:{minutes:02}:{secs:02}")
}

pub fn format_integer_with_commas(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if negative { format!("-{out}") } else { out }
}

pub fn monday_of_week(date: NaiveDate) -> NaiveDate {
    let offset = match date.weekday() {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    };
    date - Duration::days(offset)
}

pub fn week_range_for(date_key: &str) -> Option<(String, String)> {
    let date = parse_date_key(date_key)?;
    let start = monday_of_week(date);
    let end = start + Duration::days(6);
    Some((
        start.format("%Y-%m-%d").to_string(),
        end.format("%Y-%m-%d").to_string(),
    ))
}

pub fn week_bucket_key(date_key: &str) -> Option<String> {
    let date = parse_date_key(date_key)?;
    Some(monday_of_week(date).format("%Y-%m-%d").to_string())
}

pub fn month_bucket_key(date_key: &str) -> Option<String> {
    let date = parse_date_key(date_key)?;
    Some(date.format("%Y-%m").to_string())
}

pub fn previous_period_range(
    anchor: NaiveDate,
    granularity: crate::models::StatsGranularity,
) -> (NaiveDate, NaiveDate, NaiveDate, NaiveDate) {
    use crate::models::StatsGranularity::*;
    match granularity {
        Daily => {
            let cur = anchor;
            let prev = anchor - Duration::days(1);
            (prev, prev, cur, cur)
        }
        Weekly => {
            let start = monday_of_week(anchor);
            let end = start + Duration::days(6);
            let prev_start = start - Duration::days(7);
            let prev_end = start - Duration::days(1);
            (prev_start, prev_end, start, end)
        }
        Monthly => {
            let start = NaiveDate::from_ymd_opt(anchor.year(), anchor.month(), 1).unwrap_or(anchor);
            let next_start = if anchor.month() == 12 {
                NaiveDate::from_ymd_opt(anchor.year() + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(anchor.year(), anchor.month() + 1, 1)
            }
            .unwrap_or(anchor);
            let end = next_start - Duration::days(1);
            let prev_start = if anchor.month() == 1 {
                NaiveDate::from_ymd_opt(anchor.year() - 1, 12, 1)
            } else {
                NaiveDate::from_ymd_opt(anchor.year(), anchor.month() - 1, 1)
            }
            .unwrap_or(anchor);
            let prev_end = start - Duration::days(1);
            (prev_start, prev_end, start, end)
        }
        Yearly => {
            let start = NaiveDate::from_ymd_opt(anchor.year(), 1, 1).unwrap_or(anchor);
            let end = NaiveDate::from_ymd_opt(anchor.year(), 12, 31).unwrap_or(anchor);
            let prev_start = NaiveDate::from_ymd_opt(anchor.year() - 1, 1, 1).unwrap_or(anchor);
            let prev_end = NaiveDate::from_ymd_opt(anchor.year() - 1, 12, 31).unwrap_or(anchor);
            (prev_start, prev_end, start, end)
        }
    }
}

// ---------------------------------------------------------------------------
// Natural sort (§2.1)
// ---------------------------------------------------------------------------

fn normalize_for_sort(s: &str) -> String {
    s.nfkc()
        .map(|c| match c {
            '\u{06F0}'..='\u{06F9}' => char::from_u32(c as u32 - 0x06F0 + '0' as u32).unwrap_or(c),
            '\u{0660}'..='\u{0669}' => char::from_u32(c as u32 - 0x0660 + '0' as u32).unwrap_or(c),
            other => other,
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

#[derive(Debug)]
enum Run {
    Text(String),
    Number {
        significant: String,
        original_len: usize,
    },
}

fn split_runs(s: &str) -> Vec<Run> {
    let mut runs = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let digit = chars[i].is_ascii_digit();
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() == digit {
            i += 1;
        }
        let original: String = chars[start..i].iter().collect();
        if digit {
            let significant = original.trim_start_matches('0').to_string();
            runs.push(Run::Number {
                significant,
                original_len: original.len(),
            });
        } else {
            runs.push(Run::Text(original));
        }
    }
    runs
}

fn cmp_digit_strings(a: &str, b: &str) -> Ordering {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    match a.len().cmp(&b.len()) {
        Ordering::Equal => a.cmp(b),
        other => other,
    }
}

/// Natural sort comparator implementing §2.1 exactly.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let na = normalize_for_sort(a);
    let nb = normalize_for_sort(b);
    if na == nb {
        return a
            .len()
            .cmp(&b.len())
            .then_with(|| a.as_bytes().cmp(b.as_bytes()));
    }
    let ra = split_runs(&na);
    let rb = split_runs(&nb);
    for (la, lb) in ra.iter().zip(rb.iter()) {
        let order = match (la, lb) {
            (Run::Text(x), Run::Text(y)) => x.cmp(y),
            (
                Run::Number {
                    significant: x,
                    original_len: lx,
                },
                Run::Number {
                    significant: y,
                    original_len: ly,
                },
            ) => cmp_digit_strings(x, y).then_with(|| lx.cmp(ly)),
            // Number runs sort before text runs deterministically.
            (Run::Number { .. }, Run::Text(_)) => Ordering::Less,
            (Run::Text(_), Run::Number { .. }) => Ordering::Greater,
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    ra.len()
        .cmp(&rb.len())
        .then_with(|| na.len().cmp(&nb.len()))
        .then_with(|| a.as_bytes().cmp(b.as_bytes()))
}

pub fn natural_sort<T: AsRef<str>>(items: &mut [T]) {
    items.sort_by(|a, b| natural_cmp(a.as_ref(), b.as_ref()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_orders_numbers_and_persian_digits() {
        let mut items = vec!["Chapter 10", "Chapter 2", "Chapter 1", "ساعت ۱۰", "ساعت ۲"];
        items.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            items,
            vec!["Chapter 1", "Chapter 2", "Chapter 10", "ساعت ۲", "ساعت ۱۰"]
        );
    }

    #[test]
    fn natural_sort_handles_leading_zeros_and_case() {
        assert_eq!(natural_cmp("Chapter 01", "Chapter 1"), Ordering::Greater);
        assert_eq!(natural_cmp("alpha", "Beta"), Ordering::Less);
        assert_eq!(natural_cmp("same", "same"), Ordering::Equal);
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
    }

    #[test]
    fn natural_sort_tie_breaks_are_deterministic() {
        // Normalized strings are equal, so the original byte order breaks the tie.
        assert_eq!(natural_cmp("lesson.MP4", "lesson.mp4"), Ordering::Less);
        assert_eq!(natural_cmp("lesson.mp4", "lesson.MP4"), Ordering::Greater);
    }

    #[test]
    fn format_duration_and_clock() {
        assert_eq!(format_duration(45.0), "45s");
        assert_eq!(format_duration(125.0), "2m");
        assert_eq!(format_duration(3725.0), "1h 2m");
        assert_eq!(format_clock(65.0), "01:05");
        assert_eq!(format_clock(3661.0), "01:01:01");
    }

    #[test]
    fn english_numbers_and_dates() {
        assert_eq!(format_integer_with_commas(1234567), "1,234,567");
        assert_eq!(format_date_english("2026-12-18"), "Dec 18, 2026");
        assert_eq!(week_bucket_key("2026-12-20").as_deref(), Some("2026-12-14"));
        assert_eq!(week_bucket_key("2026-12-14").as_deref(), Some("2026-12-14"));
        assert_eq!(
            previous_period_range(date("2026-12-18"), crate::models::StatsGranularity::Weekly).0,
            date("2026-12-07")
        );
    }

    fn date(s: &str) -> NaiveDate {
        parse_date_key(s).unwrap()
    }
}
