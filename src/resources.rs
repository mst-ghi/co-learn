//! Side-resource classification, text decoding, subtitle conversion/caching, and VTT cue parsing.

use crate::models::{AppError, AppResult, SubtitleCue};
use chardetng::EncodingDetector;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mkv", "webm", "avi", "mov", "m4v"];
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "vtt", "ass"];

pub fn is_video_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    VIDEO_EXTENSIONS.contains(&lower.as_str())
}

pub fn is_subtitle_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    SUBTITLE_EXTENSIONS.contains(&lower.as_str())
}

pub fn resource_kind_for_extension(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "srt" | "vtt" | "ass" => "subtitle",
        "pdf" => "pdf",
        "md" | "markdown" => "markdown",
        "txt" => "txt",
        "ppt" | "pptx" => "pptx",
        _ => "other",
    }
}

pub fn is_in_app_viewable(kind: &str) -> bool {
    matches!(kind, "pdf" | "markdown" | "txt")
}

pub fn is_convertible(kind: &str, file_name: &str) -> bool {
    if kind != "subtitle" {
        return false;
    }
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "vtt" | "srt" | "ass")
}

/// Validate an optional subtitle language tag like `en`, `fa`, `pt-BR`.
pub fn is_valid_language_tag(tag: &str) -> bool {
    if tag.is_empty() || !tag.is_ascii() {
        return false;
    }
    let mut parts = tag.split('-');
    let Some(first) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&first.len()) || !first.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for part in parts {
        if !(2..=8).contains(&part.len()) || !part.chars().all(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
    }
    true
}

pub fn language_label(language: Option<&str>) -> String {
    match language.map(|l| l.to_ascii_lowercase()) {
        None => "No language".to_string(),
        Some(code) => match code.as_str() {
            "fa" | "fas" | "per" => "Persian".to_string(),
            "en" | "eng" => "English".to_string(),
            "ar" | "ara" => "Arabic".to_string(),
            "de" | "deu" | "ger" => "German".to_string(),
            "fr" | "fra" | "fre" => "French".to_string(),
            "es" | "spa" => "Spanish".to_string(),
            "it" | "ita" => "Italian".to_string(),
            "pt" | "por" => "Portuguese".to_string(),
            "ru" | "rus" => "Russian".to_string(),
            "tr" | "tur" => "Turkish".to_string(),
            "zh" | "zho" | "chi" => "Chinese".to_string(),
            "ja" | "jpn" => "Japanese".to_string(),
            "ko" | "kor" => "Korean".to_string(),
            _ => code,
        },
    }
}

fn is_arabic_char(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

fn is_hebrew_char(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x05FF)
}

fn is_latin_char(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c as u32, 0x00C0..=0x024F)
}

pub fn is_rtl_text(text: &str) -> bool {
    let mut rtl = 0usize;
    let mut ltr = 0usize;
    for c in text.chars() {
        if is_arabic_char(c) || is_hebrew_char(c) {
            rtl += 1;
        } else if is_latin_char(c) {
            ltr += 1;
        }
    }
    rtl > 0 && rtl >= ltr
}

fn arabic_ratio(text: &str) -> f64 {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters == 0 {
        return 0.0;
    }
    let arabic = text.chars().filter(|c| is_arabic_char(*c)).count();
    arabic as f64 / letters as f64
}

fn decode_with(enc: &'static encoding_rs::Encoding, bytes: &[u8]) -> String {
    let (cow, _, _) = enc.decode(bytes);
    cow.into_owned()
}

/// Decode text honoring BOMs, strict UTF-8, then chardetng/encoding_rs with a windows-1256
/// preference for Persian/Arabic legacy text (§4.4).
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(strict) = std::str::from_utf8(bytes) {
        return strict.to_string();
    }
    let mut detector = EncodingDetector::new();
    detector.feed(bytes, true);
    let guessed = detector.guess(None, true);
    let guessed_text = decode_with(guessed, bytes);
    if arabic_ratio(&guessed_text) < 0.3 {
        let cp1256 = decode_with(encoding_rs::WINDOWS_1256, bytes);
        if !cp1256.contains('\u{FFFD}') && arabic_ratio(&cp1256) > 0.5 {
            return cp1256;
        }
    }
    guessed_text
}

pub fn parse_timestamp(raw: &str) -> Option<f64> {
    let cleaned = raw.trim().replace(',', ".");
    let parts: Vec<&str> = cleaned.split(':').collect();
    let (h, m, s) = match parts.as_slice() {
        [h, m, s] => (
            h.parse::<u64>().ok()?,
            m.parse::<u64>().ok()?,
            s.parse::<f64>().ok()?,
        ),
        [m, s] => (0u64, m.parse::<u64>().ok()?, s.parse::<f64>().ok()?),
        _ => return None,
    };
    if s < 0.0 || s >= 60.0 || m >= 60 {
        return None;
    }
    Some(h as f64 * 3600.0 + m as f64 * 60.0 + s)
}

pub fn format_vtt_timestamp(seconds: f64) -> String {
    let clamped = if seconds.is_finite() && seconds > 0.0 {
        seconds
    } else {
        0.0
    };
    let total_ms = (clamped * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02}.{ms:03}")
}

fn normalize_newlines(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn srt_to_vtt(input: &str) -> AppResult<String> {
    let text = normalize_newlines(input)
        .trim_start_matches('\u{FEFF}')
        .to_string();
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(|l| l.trim_end())
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let Some(timing_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let Some((start_raw, rest_raw)) = lines[timing_idx].split_once("-->") else {
            continue;
        };
        let Some(start) = parse_timestamp(start_raw) else {
            continue;
        };
        let end_token = rest_raw.split_whitespace().next().unwrap_or("");
        let Some(end) = parse_timestamp(end_token) else {
            continue;
        };
        if end <= start {
            continue;
        }
        let body_lines = &lines[timing_idx + 1..];
        let mut body = body_lines.join("\n");
        body = body
            .replace('\u{FEFF}', "")
            .replace("<", "&lt;")
            .replace(">", "&gt;");
        let body = body.trim();
        if body.is_empty() {
            continue;
        }
        cues.push(format!(
            "{} --> {}\n{}",
            format_vtt_timestamp(start),
            format_vtt_timestamp(end),
            body
        ));
    }
    if cues.is_empty() {
        return Err(AppError::new(
            "subtitle_empty",
            "No valid subtitle cues were found.",
        ));
    }
    Ok(format!("WEBVTT\n\n{}\n", cues.join("\n\n")))
}

fn strip_ass_tags(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            for next in chars.by_ref() {
                if next == '}' {
                    break;
                }
            }
        } else if c == '\\' {
            match chars.peek().copied() {
                Some('N') | Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some('h') => {
                    chars.next();
                    out.push(' ');
                }
                Some('{') => {
                    chars.next();
                    out.push('{');
                }
                Some('}') => {
                    chars.next();
                    out.push('}');
                }
                Some(_) => {
                    chars.next();
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

pub fn ass_to_vtt(input: &str) -> AppResult<String> {
    let text = normalize_newlines(input)
        .trim_start_matches('\u{FEFF}')
        .to_string();
    let mut in_events = false;
    let mut format_fields: Vec<String> = vec![
        "Layer", "Start", "End", "Style", "Name", "MarginL", "MarginR", "MarginV", "Effect", "Text",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let mut cues = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_events = trimmed.eq_ignore_ascii_case("[Events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Format:") {
            format_fields = rest.split(',').map(|f| f.trim().to_string()).collect();
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("Dialogue:") else {
            continue;
        };
        let parts: Vec<&str> = rest
            .splitn(format_fields.len(), ',')
            .map(|p| p.trim_start())
            .collect();
        if parts.len() < format_fields.len() {
            continue;
        }
        let field = |name: &str| -> Option<&str> {
            format_fields
                .iter()
                .position(|f| f.eq_ignore_ascii_case(name))
                .and_then(|i| parts.get(i).copied())
        };
        let Some(start) = field("Start").and_then(parse_timestamp) else {
            continue;
        };
        let Some(end) = field("End").and_then(parse_timestamp) else {
            continue;
        };
        if end <= start {
            continue;
        }
        let body = strip_ass_tags(field("Text").unwrap_or(""));
        if body.is_empty() {
            continue;
        }
        let body = body
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        cues.push(format!(
            "{} --> {}\n{}",
            format_vtt_timestamp(start),
            format_vtt_timestamp(end),
            body
        ));
    }
    if cues.is_empty() {
        return Err(AppError::new(
            "subtitle_empty",
            "No valid subtitle cues were found.",
        ));
    }
    Ok(format!("WEBVTT\n\n{}\n", cues.join("\n\n")))
}

fn unescape_entities(text: &str) -> String {
    let mut out = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    if out.contains("&#") {
        let mut decoded = String::new();
        let mut chars = out.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '&' {
                let mut buf = String::new();
                while let Some(&n) = chars.peek() {
                    if n == ';' {
                        chars.next();
                        break;
                    }
                    if buf.len() > 10 || (!n.is_ascii_alphanumeric() && n != '#') {
                        break;
                    }
                    buf.push(n);
                    chars.next();
                }
                if let Some(hex) = buf.strip_prefix("#x").or_else(|| buf.strip_prefix("#X")) {
                    if let Ok(code) = u32::from_str_radix(hex, 16)
                        && let Some(ch) = char::from_u32(code)
                    {
                        decoded.push(ch);
                        continue;
                    }
                } else if let Some(dec) = buf.strip_prefix('#')
                    && let Ok(code) = dec.parse::<u32>()
                    && let Some(ch) = char::from_u32(code)
                {
                    decoded.push(ch);
                    continue;
                }
                decoded.push('&');
                decoded.push_str(&buf);
                decoded.push(';');
            } else {
                decoded.push(c);
            }
        }
        out = decoded;
    }
    out
}

fn strip_inline_markup(text: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    unescape_entities(&out)
}

pub fn parse_vtt(input: &str) -> AppResult<Vec<SubtitleCue>> {
    let text = normalize_newlines(input)
        .trim_start_matches('\u{FEFF}')
        .to_string();
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(|l| l.trim_end()).collect();
        let first_nonempty = lines.iter().position(|l| !l.trim().is_empty());
        let Some(first_idx) = first_nonempty else {
            continue;
        };
        let first = lines[first_idx].trim();
        if first.starts_with("WEBVTT")
            || first.starts_with("NOTE")
            || first.starts_with("STYLE")
            || first.starts_with("REGION")
        {
            // A WEBVTT header block may still contain cue? No: skip header/meta blocks.
            continue;
        }
        let Some(timing_rel) = lines[first_idx..].iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let timing_idx = first_idx + timing_rel;
        let Some((start_raw, rest_raw)) = lines[timing_idx].split_once("-->") else {
            continue;
        };
        let Some(start) = parse_timestamp(start_raw) else {
            continue;
        };
        let end_token = rest_raw.split_whitespace().next().unwrap_or("");
        let Some(end) = parse_timestamp(end_token) else {
            continue;
        };
        if end <= start {
            continue;
        }
        let body_lines = &lines[timing_idx + 1..];
        let mut body_parts = Vec::new();
        for line in body_lines {
            let cleaned = strip_inline_markup(line).trim().to_string();
            if !cleaned.is_empty() {
                body_parts.push(cleaned);
            }
        }
        let text = body_parts.join("\n");
        if text.trim().is_empty() {
            continue;
        }
        let rtl = is_rtl_text(&text);
        cues.push(SubtitleCue {
            start_sec: start,
            end_sec: end,
            text,
            rtl,
        });
    }
    if cues.is_empty() {
        return Err(AppError::new(
            "subtitle_empty",
            "No valid subtitle cues were found.",
        ));
    }
    Ok(cues)
}

pub fn active_cues(cues: &[SubtitleCue], time_sec: f64) -> Vec<&SubtitleCue> {
    cues.iter()
        .filter(|c| time_sec >= c.start_sec && time_sec < c.end_sec)
        .collect()
}

/// Convert subtitle bytes into normalized WebVTT text.
pub fn convert_subtitle_to_vtt_text(ext: &str, bytes: &[u8]) -> AppResult<String> {
    let decoded = decode_text(bytes);
    match ext.to_ascii_lowercase().as_str() {
        "vtt" => {
            if decoded.trim_start().starts_with("WEBVTT") {
                Ok(decoded)
            } else {
                Ok(format!(
                    "WEBVTT\n\n{}\n",
                    decoded.trim_start_matches('\u{FEFF}')
                ))
            }
        }
        "srt" => srt_to_vtt(&decoded),
        "ass" => ass_to_vtt(&decoded),
        _ => Err(AppError::new(
            "subtitle_unsupported",
            "That subtitle format is not supported.",
        )),
    }
}

pub fn subtitle_cache_filename(file_path: &Path, mtime_ms: i64, size_bytes: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(file_path.to_string_lossy().as_bytes());
    hasher.update(b"|");
    hasher.update(mtime_ms.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(size_bytes.to_string().as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.vtt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tags_validate() {
        assert!(is_valid_language_tag("en"));
        assert!(is_valid_language_tag("fa"));
        assert!(is_valid_language_tag("pt-BR"));
        assert!(is_valid_language_tag("zh-Hans"));
        assert!(!is_valid_language_tag("eng-"));
        assert!(!is_valid_language_tag("1"));
        assert!(!is_valid_language_tag("en_US"));
    }

    #[test]
    fn srt_conversion_skips_bad_cue_and_preserves_text() {
        let srt = "1\r\n00:00:01,000 --> 00:00:03,500\r\nHello\r\nworld\r\n\r\n2\r\nbad timing\r\nignored\r\n\r\n3\r\n00:00:04,000 --> 00:00:05,000\r\n<i>Bye</i>\r\n";
        let vtt = srt_to_vtt(srt).unwrap();
        assert!(vtt.starts_with("WEBVTT"));
        assert!(vtt.contains("00:00:01.000 --> 00:00:03.500"));
        assert!(vtt.contains("Hello\nworld"));
        assert!(!vtt.contains("ignored"));
        assert!(vtt.contains("00:00:04.000 --> 00:00:05.000"));
    }

    #[test]
    fn ass_conversion_strips_tags_and_newline() {
        let ass = "[Script Info]\nTitle: x\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.50,0:00:03.00,Default,,0,0,0,,{\\b1}Hi\\Nthere, friend\n";
        let vtt = ass_to_vtt(ass).unwrap();
        assert!(vtt.contains("00:00:01.500 --> 00:00:03.000"));
        assert!(vtt.contains("Hi\nthere, friend"));
        assert!(!vtt.contains("\\b1"));
    }

    #[test]
    fn bad_ass_returns_empty_error() {
        let err = ass_to_vtt("[Events]\nDialogue: bad").unwrap_err();
        assert_eq!(err.code, "subtitle_empty");
    }

    #[test]
    fn vtt_parser_handles_notes_cues_entities_and_rtl() {
        let vtt = "WEBVTT\n\nNOTE comment\n\ncue-1\n00:01.000 --> 00:03.000 align:start\n<b>Hello</b> &amp; bye\nsecond line\n\n00:00:04.000 --> 00:00:05.000\nسلام دنیا\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].start_sec, 1.0);
        assert_eq!(cues[0].end_sec, 3.0);
        assert_eq!(cues[0].text, "Hello & bye\nsecond line");
        assert!(!cues[0].rtl);
        assert!(cues[1].rtl);
        assert_eq!(cues[1].text, "سلام دنیا");
        assert_eq!(active_cues(&cues, 2.0).len(), 1);
        assert_eq!(active_cues(&cues, 3.0).len(), 0);
    }

    #[test]
    fn decode_handles_boms_utf8_and_windows_1256() {
        let utf8 = "سلام".as_bytes();
        assert_eq!(decode_text(utf8), "سلام");
        let mut bommed = vec![0xFF, 0xFE];
        for unit in "Hello".encode_utf16() {
            bommed.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_text(&bommed), "Hello");
        let cp1256 = [0xD3, 0xE1, 0xC7, 0xE3];
        assert_eq!(decode_text(&cp1256), "سلام");
    }

    #[test]
    fn cache_name_depends_on_identity() {
        let a = subtitle_cache_filename(Path::new("/course/a.srt"), 10, 100);
        let b = subtitle_cache_filename(Path::new("/course/a.srt"), 11, 100);
        let c = subtitle_cache_filename(Path::new("/course/a.srt"), 10, 100);
        assert_ne!(a, b);
        assert_eq!(a, c);
        assert!(a.ends_with(".vtt"));
    }

    #[test]
    fn labels_and_kinds() {
        assert_eq!(language_label(Some("fa")), "Persian");
        assert_eq!(language_label(Some("xx")), "xx");
        assert_eq!(resource_kind_for_extension("SRT"), "subtitle");
        assert_eq!(resource_kind_for_extension("pptx"), "pptx");
        assert_eq!(resource_kind_for_extension("bin"), "other");
    }
}
