use crate::model::{LyricLine, LyricWord, LyricsData, LyricsSource, Track};
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

const USER_AGENT: &str = concat!(
    "Tuner/",
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);

#[derive(Debug, Clone)]
pub struct LyricsClient {
    http: Client,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibRecord {
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: Option<bool>,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    has_word_sync: Option<bool>,
    #[serde(default)]
    lyricsfile: Option<String>,
}

impl Default for LyricsClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LyricsClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { http }
    }

    pub async fn fetch_from_lrclib(&self, track: &Track) -> Option<LyricsData> {
        let clean_title = clean_track_title(&track.title);
        let artist = clean_artist_name(track.primary_artist());

        // 1. Exact /api/get lookup
        if let Some(record) = self.query_get(&track.title, &artist, track).await {
            if let Some(parsed) = record_to_lyrics(&track.id, track, &record) {
                return Some(parsed);
            }
        }
        if clean_title != track.title {
            if let Some(record) = self.query_get(&clean_title, &artist, track).await {
                if let Some(parsed) = record_to_lyrics(&track.id, track, &record) {
                    return Some(parsed);
                }
            }
        }

        // 2. Fallback /api/search with scored best match
        let q = format!("{clean_title} {artist}");
        if let Some(record) = self.query_search(&q, &clean_title, &artist, track.duration_secs).await {
            if let Some(parsed) = record_to_lyrics(&track.id, track, &record) {
                return Some(parsed);
            }
        }

        // 3. Last-chance title-only search when artist tag includes extra noise
        if let Some(record) = self
            .query_search(&clean_title, &clean_title, &artist, track.duration_secs)
            .await
        {
            if let Some(parsed) = record_to_lyrics(&track.id, track, &record) {
                return Some(parsed);
            }
        }

        None
    }

    async fn query_get(
        &self,
        title: &str,
        artist: &str,
        track: &Track,
    ) -> Option<LrcLibRecord> {
        let mut params = vec![
            ("track_name", title.to_string()),
            ("artist_name", artist.to_string()),
        ];
        if let Some(album) = &track.album {
            if !album.name.is_empty() {
                params.push(("album_name", album.name.clone()));
            }
        }
        if let Some(dur) = track.duration_secs {
            if dur > 0 {
                params.push(("duration", dur.to_string()));
            }
        }

        let resp = self
            .http
            .get("https://lrclib.net/api/get")
            .query(&params)
            .send()
            .await
            .ok()?;

        if !resp.status().is_success() {
            return None;
        }
        resp.json::<LrcLibRecord>().await.ok()
    }

    async fn query_search(
        &self,
        query: &str,
        target_title: &str,
        target_artist: &str,
        duration_secs: Option<u32>,
    ) -> Option<LrcLibRecord> {
        let resp = self
            .http
            .get("https://lrclib.net/api/search")
            .query(&[("q", query)])
            .send()
            .await
            .ok()?;

        if !resp.status().is_success() {
            return None;
        }
        let candidates = resp.json::<Vec<LrcLibRecord>>().await.ok()?;
        pick_best_candidate(candidates, target_title, target_artist, duration_secs)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextMatch {
    Exact,
    Partial,
    None,
}

fn text_match(a: &str, b: &str) -> TextMatch {
    if a.is_empty() || b.is_empty() {
        TextMatch::None
    } else if a == b {
        TextMatch::Exact
    } else if a.contains(b) || b.contains(a) {
        TextMatch::Partial
    } else {
        TextMatch::None
    }
}

fn pick_best_candidate(
    candidates: Vec<LrcLibRecord>,
    target_title: &str,
    target_artist: &str,
    duration_secs: Option<u32>,
) -> Option<LrcLibRecord> {
    let norm_title = normalize_text(target_title);
    let norm_artist = normalize_text(target_artist);

    candidates
        .into_iter()
        .filter_map(|rec| {
            // Lyrics for a different song are worse than none: the title has to
            // match, plus either the artist or the duration.
            let rec_title = normalize_text(rec.track_name.as_deref().unwrap_or(""));
            let rec_artist = normalize_text(rec.artist_name.as_deref().unwrap_or(""));
            let title_match = text_match(&rec_title, &norm_title);
            let artist_match = text_match(&rec_artist, &norm_artist);
            let duration_diff = duration_secs
                .zip(rec.duration)
                .map(|(target, found)| (f64::from(target) - found).abs());
            if title_match == TextMatch::None
                || (artist_match == TextMatch::None && !duration_diff.is_some_and(|d| d <= 3.0))
            {
                return None;
            }

            let mut score: i32 = 0;
            if rec.has_word_sync.unwrap_or(false) && rec.lyricsfile.is_some() {
                score += 45;
            }
            if rec.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                score += 30;
            } else if rec.plain_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                score += 10;
            } else if !rec.instrumental.unwrap_or(false) {
                score -= 100;
            }

            score += match title_match {
                TextMatch::Exact => 40,
                TextMatch::Partial => 20,
                TextMatch::None => 0,
            };
            score += match artist_match {
                TextMatch::Exact => 35,
                TextMatch::Partial => 18,
                TextMatch::None => 0,
            };
            if let Some(diff) = duration_diff {
                if diff <= 2.0 {
                    score += 35;
                } else if diff <= 6.0 {
                    score += 15;
                } else if diff > 20.0 {
                    score -= 40;
                }
            }

            Some((score, rec))
        })
        .filter(|(score, _)| *score > 0)
        .max_by_key(|(score, _)| *score)
        .map(|(_, rec)| rec)
}

fn record_to_lyrics(track_id: &str, track: &Track, rec: &LrcLibRecord) -> Option<LyricsData> {
    if rec.instrumental.unwrap_or(false) {
        return Some(LyricsData {
            track_id: track_id.to_string(),
            title: track.title.clone(),
            artist: track.artist_line(),
            source: LyricsSource::Instrumental,
            instrumental: true,
            lines: Vec::new(),
            plain_text: "Instrumental".to_string(),
        });
    }

    if rec.has_word_sync.unwrap_or(false) {
        if let Some(lf) = rec.lyricsfile.as_deref() {
            let lines = parse_lrclib_lyricsfile(lf);
            if !lines.is_empty() {
                let plain_text = rec
                    .plain_lyrics
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        lines
                            .iter()
                            .map(|l| l.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    });
                return Some(LyricsData {
                    track_id: track_id.to_string(),
                    title: track.title.clone(),
                    artist: track.artist_line(),
                    source: LyricsSource::LrcLibWordSynced,
                    instrumental: false,
                    lines,
                    plain_text,
                });
            }
        }
    }

    if let Some(synced) = rec.synced_lyrics.as_deref() {
        let lines = parse_lrc(synced);
        if !lines.is_empty() {
            let has_words = lines.iter().any(|l| !l.words.is_empty());
            let plain_text = rec
                .plain_lyrics
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    lines
                        .iter()
                        .map(|l| l.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                });
            return Some(LyricsData {
                track_id: track_id.to_string(),
                title: track.title.clone(),
                artist: track.artist_line(),
                source: if has_words {
                    LyricsSource::LrcLibWordSynced
                } else {
                    LyricsSource::LrcLibSynced
                },
                instrumental: false,
                lines,
                plain_text,
            });
        }
    }

    if let Some(plain) = rec.plain_lyrics.as_deref() {
        let trimmed = plain.trim();
        if !trimmed.is_empty() {
            let lines = trimmed
                .lines()
                .map(|l| LyricLine {
                    start_ms: 0,
                    end_ms: None,
                    text: l.trim_end().to_string(),
                    words: Vec::new(),
                })
                .collect();
            return Some(LyricsData {
                track_id: track_id.to_string(),
                title: track.title.clone(),
                artist: track.artist_line(),
                source: LyricsSource::LrcLibPlain,
                instrumental: false,
                lines,
                plain_text: trimmed.to_string(),
            });
        }
    }

    None
}

/// Parses standard LRC (`[mm:ss.xx]`, `[mm:ss.xxx]`), multi-timestamp lines,
/// and enhanced LRC word tags (`<mm:ss.xx> word`).
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    let mut offset_ms: i64 = 0;

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(inner) = trimmed.strip_prefix("[offset:").and_then(|s| s.strip_suffix(']')) {
            if let Ok(parsed) = inner.trim().parse::<i64>() {
                offset_ms = parsed;
            }
            continue;
        }

        let mut rest = trimmed;
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(end_idx) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..end_idx];
            if let Some(ms) = parse_timestamp_ms(tag) {
                timestamps.push(ms);
                rest = &rest[end_idx + 1..];
            } else {
                // Without a preceding timestamp this is a metadata tag such as
                // [ar:...]; after one it is lyric text such as "[Chorus]".
                break;
            }
        }

        if timestamps.is_empty() {
            continue;
        }

        let content = rest.trim();
        let (clean_text, words) = parse_enhanced_lrc_words(content, offset_ms);

        for ts in timestamps {
            let adjusted = (ts as i64 - offset_ms).max(0) as u64;
            lines.push(LyricLine {
                start_ms: adjusted,
                end_ms: None,
                text: clean_text.clone(),
                words: words.clone(),
            });
        }
    }

    lines.sort_by_key(|l| l.start_ms);
    for i in 0..lines.len() {
        if lines[i].end_ms.is_none() {
            lines[i].end_ms = lines.get(i + 1).map(|next| next.start_ms);
        }
        for w_idx in 0..lines[i].words.len() {
            if lines[i].words[w_idx].end_ms <= lines[i].words[w_idx].start_ms {
                let fallback_end = lines[i]
                    .words
                    .get(w_idx + 1)
                    .map(|nw| nw.start_ms)
                    .or(lines[i].end_ms)
                    .unwrap_or(lines[i].words[w_idx].start_ms + 400);
                lines[i].words[w_idx].end_ms = fallback_end;
            }
        }
    }
    lines
}

fn parse_enhanced_lrc_words(content: &str, offset_ms: i64) -> (String, Vec<LyricWord>) {
    if !content.contains('<') {
        return (content.to_string(), Vec::new());
    }

    let mut clean = String::with_capacity(content.len());
    let mut words = Vec::new();
    let mut cursor = 0usize;
    let mut active_start: Option<u64> = None;

    while cursor < content.len() {
        if content[cursor..].starts_with('<') {
            if let Some(rel_end) = content[cursor..].find('>') {
                let tag = &content[cursor + 1..cursor + rel_end];
                if let Some(ts) = parse_timestamp_ms(tag) {
                    let adj = (ts as i64 - offset_ms).max(0) as u64;
                    if let Some(last) = words.last_mut() {
                        let w: &mut LyricWord = last;
                        w.end_ms = adj;
                    }
                    active_start = Some(adj);
                    cursor += rel_end + 1;
                    continue;
                }
            }
        }

        // A '<' that did not parse as a tag above is literal text (e.g. "<3"),
        // so search past it to guarantee progress.
        let search_from = cursor + usize::from(content[cursor..].starts_with('<'));
        let next_tag = content[search_from..]
            .find('<')
            .map_or(content.len(), |p| search_from + p);
        let segment = &content[cursor..next_tag];
        if !segment.is_empty() {
            clean.push_str(segment);
            if let Some(start_ms) = active_start {
                words.push(LyricWord {
                    text: segment.to_string(),
                    start_ms,
                    end_ms: start_ms + 300,
                });
            }
        }
        cursor = next_tag;
    }

    if words.is_empty() {
        (content.to_string(), Vec::new())
    } else {
        (clean.trim().to_string(), words)
    }
}

/// Parses LRCLIB's YAML-like `lyricsfile` payload with line and word timestamps.
pub fn parse_lrclib_lyricsfile(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    let mut in_lines = false;
    let mut in_words = false;
    let mut current_line: Option<LyricLine> = None;
    let mut current_word: Option<LyricWord> = None;

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "lines:" {
            in_lines = true;
            in_words = false;
            continue;
        }
        if !in_lines {
            continue;
        }

        if raw_line.starts_with("- text:") {
            if let Some(w) = current_word.take() {
                if let Some(l) = current_line.as_mut() {
                    l.words.push(w);
                }
            }
            if let Some(l) = current_line.take() {
                lines.push(l);
            }
            in_words = false;
            let val = raw_line.trim_start_matches("- text:").trim();
            current_line = Some(LyricLine {
                start_ms: 0,
                end_ms: None,
                text: unquote_yaml_str(val),
                words: Vec::new(),
            });
            continue;
        }

        if trimmed == "words:" {
            in_words = true;
            continue;
        }

        if in_words {
            if let Some(rest) = trimmed.strip_prefix("- text:") {
                if let Some(w) = current_word.take() {
                    if let Some(l) = current_line.as_mut() {
                        l.words.push(w);
                    }
                }
                current_word = Some(LyricWord {
                    text: unquote_yaml_str(rest.trim()),
                    start_ms: 0,
                    end_ms: 0,
                });
            } else if let Some(rest) = trimmed.strip_prefix("start_ms:") {
                if let (Some(w), Ok(v)) = (current_word.as_mut(), rest.trim().parse::<u64>()) {
                    w.start_ms = v;
                }
            } else if let Some(rest) = trimmed.strip_prefix("end_ms:") {
                if let (Some(w), Ok(v)) = (current_word.as_mut(), rest.trim().parse::<u64>()) {
                    w.end_ms = v;
                }
            }
        } else if let Some(l) = current_line.as_mut() {
            if let Some(rest) = trimmed.strip_prefix("start_ms:") {
                if let Ok(v) = rest.trim().parse::<u64>() {
                    l.start_ms = v;
                }
            } else if let Some(rest) = trimmed.strip_prefix("end_ms:") {
                if let Ok(v) = rest.trim().parse::<u64>() {
                    l.end_ms = Some(v);
                }
            }
        }
    }

    if let Some(w) = current_word.take() {
        if let Some(l) = current_line.as_mut() {
            l.words.push(w);
        }
    }
    if let Some(l) = current_line.take() {
        lines.push(l);
    }

    lines.sort_by_key(|l| l.start_ms);
    lines
}

fn unquote_yaml_str(raw: &str) -> String {
    let s = raw.trim();
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        serde_json::from_str::<String>(s).unwrap_or_else(|_| s[1..s.len() - 1].to_string())
    } else if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
        s[1..s.len() - 1].replace("''", "'")
    } else {
        s.to_string()
    }
}

fn parse_timestamp_ms(tag: &str) -> Option<u64> {
    let (mins_str, sec_part) = tag.trim().split_once(':')?;
    let mins: u64 = mins_str.parse().ok()?;
    let (secs_str, frac_str) = match sec_part.split_once('.') {
        Some((s, f)) => (s, f),
        None => (sec_part, "0"),
    };
    let secs: u64 = secs_str.parse().ok()?;
    let frac_ms: u64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<u64>().ok()? * 100,
        2 => frac_str.parse::<u64>().ok()? * 10,
        _ => frac_str.get(..3)?.parse::<u64>().ok()?,
    };
    mins.checked_mul(60)?
        .checked_add(secs)?
        .checked_mul(1000)?
        .checked_add(frac_ms)
}

pub fn clean_track_title(title: &str) -> String {
    // ASCII lowercasing keeps byte offsets valid for the original string.
    let mut out = title.to_string();
    for suffix in [
        "(Official Video)",
        "(Official Music Video)",
        "(Official Audio)",
        "(Official Lyric Video)",
        "(Lyric Video)",
        "(Lyrics)",
        "(Audio)",
        "[Official Video]",
        "[Official Music Video]",
        "[Official Audio]",
        "[Lyrics]",
        "(HD)",
        "(4K)",
    ] {
        if let Some(idx) = out.to_ascii_lowercase().find(&suffix.to_ascii_lowercase()) {
            out.replace_range(idx..idx + suffix.len(), "");
        }
    }
    if let Some(idx) = out.to_ascii_lowercase().find(" (feat.") {
        out.truncate(idx);
    } else if let Some(idx) = out.to_ascii_lowercase().find(" [feat.") {
        out.truncate(idx);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_artist_name(artist: &str) -> String {
    artist
        .split([',', '&'])
        .next()
        .unwrap_or(artist)
        .replace(" - Topic", "")
        .trim()
        .to_string()
}

fn normalize_text(input: &str) -> String {
    input
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_multi_timestamp_lrc() {
        let lrc = "[ti:Test]\n[00:10.50][00:45.00]Chorus line\n[00:20.123]Verse line\n";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].start_ms, 10_500);
        assert_eq!(lines[0].text, "Chorus line");
        assert_eq!(lines[1].start_ms, 20_123);
        assert_eq!(lines[1].text, "Verse line");
        assert_eq!(lines[2].start_ms, 45_000);
        assert_eq!(lines[2].text, "Chorus line");
    }

    #[test]
    fn parses_enhanced_lrc_words() {
        let lrc = "[00:05.00] <00:05.00>Hello <00:05.50>world\n";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(lines[0].words.len(), 2);
        assert_eq!(lines[0].words[0].text, "Hello ");
        assert_eq!(lines[0].words[0].start_ms, 5000);
        assert_eq!(lines[0].words[0].end_ms, 5500);
    }

    #[test]
    fn parses_lrclib_lyricsfile_word_sync() {
        let raw = r#"version: "1.0"
metadata:
  title: Test
lines:
- text: "Hello world"
  start_ms: 1000
  end_ms: 2500
  words:
  - text: "Hello "
    start_ms: 1000
    end_ms: 1700
  - text: "world"
    start_ms: 1700
    end_ms: 2500
"#;
        let lines = parse_lrclib_lyricsfile(raw);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(lines[0].words.len(), 2);
        assert_eq!(lines[0].words[1].text, "world");
        assert_eq!(lines[0].words[1].end_ms, 2500);
    }

    #[test]
    fn literal_angle_brackets_do_not_hang_the_parser() {
        let lines = parse_lrc("[00:01.00]I <3 you\n[00:02.00]<00:02.00>a <b> <3\n");
        assert_eq!(lines[0].text, "I <3 you");
        assert!(lines[0].words.is_empty());
        assert_eq!(lines[1].text, "a <b> <3");
    }

    #[test]
    fn keeps_bracketed_text_after_a_timestamp() {
        let lines = parse_lrc("[ar:Someone]\n[00:01.00][Chorus] la la\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "[Chorus] la la");
    }

    #[test]
    fn malformed_and_non_ascii_input_does_not_panic() {
        assert_eq!(parse_timestamp_ms("00:01.1é5"), None);
        assert_eq!(parse_timestamp_ms("99999999999999999999:00"), None);
        assert_eq!(parse_timestamp_ms("18446744073709551615:00"), None);
        // 'İ' grows when lowercased, which used to shift the byte offsets.
        assert_eq!(clean_track_title("İİİ é (Official Video)"), "İİİ é");
        assert_eq!(clean_track_title("Şarkı İİ (feat. É)"), "Şarkı İİ");
    }

    #[test]
    fn rejects_lyrics_for_a_different_song() {
        let rec = |title: &str, artist: &str, duration: f64| LrcLibRecord {
            track_name: Some(title.into()),
            artist_name: Some(artist.into()),
            duration: Some(duration),
            instrumental: None,
            plain_lyrics: None,
            synced_lyrics: Some("[00:01.00]x".into()),
            has_word_sync: None,
            lyricsfile: None,
        };
        let pick = |recs| pick_best_candidate(recs, "Hello", "Adele", Some(295));
        assert!(pick(vec![rec("Goodbye", "Adele", 295.0)]).is_none());
        assert!(pick(vec![rec("Hello", "Lionel Richie", 250.0)]).is_none());
        let best = pick(vec![rec("Hello", "Lionel Richie", 250.0), rec("Hello", "Adele", 296.0)]);
        assert_eq!(best.unwrap().artist_name.as_deref(), Some("Adele"));
    }

    #[test]
    fn active_line_binary_search() {
        let data = LyricsData {
            source: LyricsSource::LrcLibSynced,
            lines: vec![
                LyricLine { start_ms: 1000, end_ms: Some(2000), text: "A".into(), words: vec![] },
                LyricLine { start_ms: 3000, end_ms: Some(5000), text: "B".into(), words: vec![] },
            ],
            ..Default::default()
        };
        assert_eq!(data.active_line_index(500), None);
        assert_eq!(data.active_line_index(1000), Some(0));
        assert_eq!(data.active_line_index(2999), Some(0));
        assert_eq!(data.active_line_index(3000), Some(1));
    }
}
