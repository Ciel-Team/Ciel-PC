//! Lyrics asked of the phone, as 2.x asks them (`askPhoneForLyrics`): its own lookup,
//! finished or in flight, saves the computer one of its own.

use serde::{Deserialize, Serialize};

use crate::lyrics::{Found, Line, Part, Source, Word};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WireSyllable {
    pub start_ms: i64,
    pub end_ms: i64,
    pub start_char: usize,
    pub end_char: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WireWord {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub syllables: Vec<WireSyllable>,
}

/// The desktop's LyricLine, field for field.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WireLine {
    pub time_ms: i64,
    pub text: String,
    pub words: Vec<WireWord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sung_until_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Box<WireLine>>,
    /// start or end.
    pub alignment: String,
}

/// The phone's names for the sources, in [`Source::ALL`]'s order (`LanConnect.kt`).
const NAMES: [&str; 11] = [
    "lrc-red",
    "bini",
    "better-lyrics",
    "better-lyrics-portato",
    "lyrics-plus",
    "unison",
    "youtube-captions",
    "youtube-music",
    "kugou",
    "lrclib",
    "genius",
];

fn line(wire: WireLine) -> Line {
    let words = wire.words.into_iter().map(|word| {
        let chars: Vec<char> = word.text.chars().collect();
        let parts = match word.syllables.is_empty() {
            true => vec![Part {
                from: word.start_ms,
                to: word.end_ms,
                text: word.text,
            }],
            false => word
                .syllables
                .iter()
                .map(|s| {
                    // The phone's numbers are not trusted: out of range or reversed is empty.
                    let end = s.end_char.min(chars.len());
                    let start = s.start_char.min(end);
                    Part {
                        from: s.start_ms,
                        to: s.end_ms,
                        text: chars[start..end].iter().collect(),
                    }
                })
                .collect(),
        };
        Word(parts)
    });
    Line {
        from: wire.time_ms,
        text: wire.text,
        words: words.collect(),
        until: wire.sung_until_ms,
        backing: wire.background.map(|b| Box::new(line(*b))),
        right: wire.alignment == "end",
    }
}

/// The phone's answer as lyrics Ciel shows; None when it found none or named a source
/// this Ciel doesn't know.
pub fn found(source: Option<&str>, lines: Vec<WireLine>) -> Option<Found> {
    let at = NAMES.iter().position(|name| Some(*name) == source)?;
    Found::new(Source::ALL[at], lines.into_iter().map(line).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phones_lines_become_ours() {
        let wire: Vec<WireLine> = serde_json::from_str(
            r#"[{"timeMs":1000,"text":"Hello there","words":[{"startMs":1000,"endMs":1400,"text":"Hello","syllables":[{"startMs":1000,"endMs":1200,"startChar":0,"endChar":3},{"startMs":1200,"endMs":1400,"startChar":3,"endChar":5}]}],"alignment":"end"}]"#,
        )
        .unwrap();
        let found = found(Some("lrclib"), wire).unwrap();
        assert_eq!(found.source, Source::Lrclib);
        let first = &found.lines[0];
        assert!(first.right);
        assert_eq!(first.words[0].0[1].text, "lo");
        assert!(super::found(Some("nowhere"), Vec::new()).is_none());
        let reversed = r#"[{"timeMs":0,"text":"Hi","words":[{"text":"Hi","syllables":[{"startChar":9,"endChar":1}]}]}]"#;
        let lines: Vec<WireLine> = serde_json::from_str(reversed).unwrap();
        assert!(super::found(Some("lrclib"), lines).is_some());
    }
}
