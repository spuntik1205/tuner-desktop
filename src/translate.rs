//! Romanized and translated lyrics, from the web service behind Google Translate.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One entry per lyrics line; `None` where there is nothing to add to the original.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LyricsExtras {
    pub romanized: Vec<Option<String>>,
    pub translated: Vec<Option<String>>,
}

pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ar", "Arabic"),
    ("zh-CN", "Chinese"),
    ("cs", "Czech"),
    ("nl", "Dutch"),
    ("fr", "French"),
    ("de", "German"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sk", "Slovak"),
    ("es", "Spanish"),
    ("sv", "Swedish"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
];

pub async fn fetch(http: &reqwest::Client, lines: &[String], lang: &str) -> Result<LyricsExtras> {
    const MAX_CHARS: usize = 3000;
    let mut extras = LyricsExtras {
        romanized: vec![None; lines.len()],
        translated: vec![None; lines.len()],
    };
    let mut batch: Vec<usize> = Vec::new();
    let mut chars = 0;
    for (i, line) in lines.iter().enumerate() {
        // Blank lines confuse the service's line breaks.
        if line.trim().is_empty() {
            continue;
        }
        let len = line.chars().count();
        if !batch.is_empty() && chars + len > MAX_CHARS {
            fetch_batch(http, lines, &batch, lang, &mut extras).await?;
            batch.clear();
            chars = 0;
        }
        batch.push(i);
        chars += len + 3;
    }
    if !batch.is_empty() {
        fetch_batch(http, lines, &batch, lang, &mut extras).await?;
    }
    Ok(extras)
}

async fn fetch_batch(
    http: &reqwest::Client,
    lines: &[String],
    batch: &[usize],
    lang: &str,
    extras: &mut LyricsExtras,
) -> Result<()> {
    // Plain line breaks get lost when Japanese is romanized, so a sign separates the lines.
    let text: Vec<String> = batch.iter().map(|&i| lines[i].trim().replace('¶', "")).collect();
    let resp = http
        .post("https://translate.googleapis.com/translate_a/single")
        .query(&[("client", "gtx"), ("sl", "auto"), ("tl", lang), ("dj", "1")])
        .query(&[("dt", "t"), ("dt", "rm")])
        .form(&[("q", text.join("\n¶\n"))])
        .send()
        .await
        .context("Could not reach the translation service")?;
    if !resp.status().is_success() {
        bail!("The translation service answered HTTP {}", resp.status().as_u16());
    }
    let reply: Value = resp.json().await?;
    let (romanized, translated) = parse_reply(&reply, &text);
    for ((&i, r), t) in batch.iter().zip(romanized).zip(translated) {
        extras.romanized[i] = r;
        extras.translated[i] = t;
    }
    Ok(())
}

type Lines = Vec<Option<String>>;

fn parse_reply<S: AsRef<str>>(reply: &Value, original: &[S]) -> (Lines, Lines) {
    let joined = |key: &str| -> String {
        let parts = reply["sentences"].as_array().into_iter().flatten();
        parts.filter_map(|s| s[key].as_str()).collect()
    };
    let per_line = |text: String| -> Lines {
        let lines: Vec<&str> = text.split('¶').map(str::trim).collect();
        if lines.len() != original.len() {
            // Better nothing than text next to the wrong line.
            return vec![None; original.len()];
        }
        let differs = |a: &str, b: &str| !a.is_empty() && a.to_lowercase() != b.to_lowercase();
        lines
            .iter()
            .zip(original)
            .map(|(line, orig)| differs(line, orig.as_ref()).then(|| line.to_string()))
            .collect()
    };
    (per_line(joined("src_translit")), per_line(joined("trans")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replies_are_matched_to_lines() {
        let reply = json!({ "sentences": [
            { "trans": "Where did you go? ", "orig": "どこに。" },
            { "trans": "To the mountain\n¶\n", "orig": "山に\n¶\n" },
            { "trans": "hello", "orig": "Hello" },
            { "src_translit": "doko ni. Yama ni ¶ Hello" },
        ]});
        let (romanized, translated) = parse_reply(&reply, &["どこに。山に", "Hello"]);
        assert_eq!(romanized, [Some("doko ni. Yama ni".to_string()), None]);
        assert_eq!(translated, [Some("Where did you go? To the mountain".to_string()), None]);
        // A different number of lines cannot be matched up.
        assert_eq!(parse_reply(&reply, &["a", "b", "c"]).1, [None, None, None]);
    }

    #[tokio::test]
    #[ignore = "talks to Google Translate"]
    async fn translates_and_romanizes() {
        let lines: Vec<String> = ["안녕하세요", "", "친구야 놀자"].map(String::from).to_vec();
        let extras = fetch(&reqwest::Client::new(), &lines, "en").await.unwrap();
        println!("{extras:?}");
        assert!(extras.romanized[0].as_ref().unwrap().contains("annyeong"));
        assert!(extras.translated[2].as_ref().unwrap().to_lowercase().contains("play"));
        assert_eq!(extras.translated[1], None);

        // Japanese is the language where line breaks alone are not enough.
        let lines: Vec<String> = ["沈むように溶けてゆくように", "二人だけの空が広がる夜に"].map(String::from).to_vec();
        let extras = fetch(&reqwest::Client::new(), &lines, "en").await.unwrap();
        assert!(extras.romanized[0].as_ref().unwrap().starts_with("Shizumu"));
        assert!(extras.romanized[1].as_ref().unwrap().ends_with("yoru ni"));
        assert!(extras.translated.iter().all(Option::is_some));
    }
}
