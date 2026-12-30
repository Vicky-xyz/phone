use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize)]
pub struct LyricLine {
    #[serde(rename = "timeMs")]
    pub time_ms: i64,
    pub text: String,
}

/// Collision-resistant 128-bit SHA-256 hex filename key (fixes 32-bit hashCode collisions).
pub fn lyric_key(uri: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(uri.as_bytes());
    let digest = hasher.finalize();
    hex::encode(&digest[..16])
}

/// Parses synced `.lrc` timestamps (`[mm:ss]`, `[mm:ss.xx]`, `[mm:ss:xxx]`) or plain text lines.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut stamps: Vec<i64> = Vec::new();
        let mut rest = line;

        while let Some(start) = rest.find('[') {
            if let Some(end_rel) = rest[start..].find(']') {
                let end = start + end_rel;
                let tag = &rest[start + 1..end];
                if let Some(ms) = parse_timestamp(tag) {
                    stamps.push(ms);
                    rest = &rest[end + 1..];
                    continue;
                }
            }
            break;
        }

        if stamps.is_empty() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('[') {
                out.push(LyricLine {
                    time_ms: -1,
                    text: trimmed.to_string(),
                });
            }
        } else {
            let text = strip_timestamps(line);
            for ms in stamps {
                out.push(LyricLine {
                    time_ms: ms,
                    text: text.clone(),
                });
            }
        }
    }

    if out.iter().any(|l| l.time_ms >= 0) {
        out.retain(|l| l.time_ms >= 0);
        out.sort_by_key(|l| l.time_ms);
    }
    out
}

fn parse_timestamp(tag: &str) -> Option<i64> {
    let (mm_str, sec_part) = tag.split_once(':')?;
    if mm_str.is_empty() || mm_str.len() > 3 || !mm_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (ss_str, frac_str) = if let Some(pair) = sec_part.split_once('.') {
        pair
    } else if let Some(pair) = sec_part.split_once(':') {
        pair
    } else {
        (sec_part, "")
    };
    if ss_str.is_empty() || ss_str.len() > 2 || !ss_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if frac_str.len() > 3 || !frac_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mm: i64 = mm_str.parse().ok()?;
    let ss: i64 = ss_str.parse().ok()?;
    let frac: i64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<i64>().ok()? * 100,
        2 => frac_str.parse::<i64>().ok()? * 10,
        _ => frac_str[..3].parse::<i64>().ok()?,
    };
    Some((mm * 60 + ss) * 1000 + frac)
}

fn strip_timestamps(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut i = 0;
    let bytes = line.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(close_rel) = line[i..].find(']') {
                let tag = &line[i + 1..i + close_rel];
                if parse_timestamp(tag).is_some() {
                    i += close_rel + 1;
                    continue;
                }
            }
        }
        let ch = line[i..].chars().next().unwrap();
        result.push(ch);
        i += ch.len_utf8();
    }
    result.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc() {
        let lines = parse_lrc("[00:12.50][01:02.05]Hello Moon\n[ar:Artist]");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 12_500);
        assert_eq!(lines[1].time_ms, 62_050);
        assert_eq!(lines[0].text, "Hello Moon");
    }

    #[test]
    fn sha256_lyric_key_len() {
        assert_eq!(lyric_key("content://media/external/audio/media/42").len(), 32);
    }
}
