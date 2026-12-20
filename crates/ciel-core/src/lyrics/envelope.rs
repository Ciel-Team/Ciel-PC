//! Opens whatever a provider sent: TTML, LRC, karaoke or plain text, inside any number of
//! JSON wrappings.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::{
    lrc::{read, read_karaoke, read_plain, unescape},
    model::Line,
    ttml,
};

/// Where providers put the text, most exact first.
const KEYS: [&str; 16] = [
    "ttml",
    "ttmlContent",
    "lyrics",
    "lrc",
    "content",
    "text",
    "plainLyrics",
    "syncedLyrics",
    "line",
    "lines",
    "lyric",
    "data",
    "result",
    "response",
    "metadata",
    "words",
];

fn find(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => {
            let text = text.trim();
            match serde_json::from_str(text) {
                Ok(inner @ (Value::Object(_) | Value::Array(_))) => find(&inner),
                _ => Some(text.to_owned()).filter(|text| !text.is_empty()),
            }
        }
        Value::Array(all) => {
            let all: Vec<String> = all.iter().filter_map(find).collect();
            (!all.is_empty()).then(|| all.join("\n"))
        }
        Value::Object(all) => {
            let error = all.get("error");
            let failed = all.get("isError") == Some(&Value::Bool(true))
                || all.get("ok") == Some(&Value::Bool(false))
                || error.is_some_and(|e| !e.is_null() && *e != false && *e != "");
            let mut keys = KEYS.iter().filter(|_| !failed);
            keys.find_map(|key| find(all.get(*key)?))
        }
        _ => None,
    }
}

pub fn open(text: &str) -> Vec<Line> {
    static TTML: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(<|&lt;)tt[\s>]|www\.w3\.org/ns/ttml").expect("it is fixed")
    });
    let text = text.trim_start_matches('\u{feff}').trim();
    let text = match serde_json::from_str::<Value>(text) {
        Ok(value) => find(&value).unwrap_or_default(),
        Err(_) => text.to_owned(),
    };
    if TTML.is_match(&text) {
        return match text.contains('<') {
            true => ttml::read(&text),
            false => ttml::read(&unescape(&text)),
        };
    }
    if text.starts_with('<') {
        // A web page, or a wrapped karaoke file.
        return read_karaoke(&text);
    }
    let readers = [read_karaoke, read, read_plain];
    let found = readers.iter().map(|read| read(&text));
    let mut found = found.skip_while(|lines| lines.iter().all(Line::is_gap));
    found.next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_wrappings_but_not_errors() {
        let wrapped = r#"{"data":"{\"lyrics\":\"[00:01.00]one\\n[00:02.00]two\"}"}"#;
        assert_eq!(open(wrapped).len(), 2);
        assert!(open(r#"{"error":"not found"}"#).is_empty());
        assert!(open("<html>Not here</html>").is_empty());
    }
}
