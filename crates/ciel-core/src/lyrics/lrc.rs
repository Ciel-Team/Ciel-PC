//! Reads the plain text formats: LRC by lines, LRC by words, and the karaoke files of
//! QQ Music and NetEase.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::model::{LEAST_GAP, Line, Run, Word, with_gaps, words};

/// How long the last word of a song lasts, when nothing says.
const TAIL: i64 = 800;

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("it is fixed"));
    };
}
pattern!(LINE_STAMP, r"^\[(\d{1,3}):(\d{2})[.:](\d{2,3})\]");
pattern!(FIRST_STAMP, r"\[\d{1,3}:\d{2}[.:]\d{2,3}\]");
pattern!(WORD_STAMP, r"<(\d{1,3}):(\d{2})[.:](\d{2,3})>");
pattern!(KARAOKE_LINE, r"^\[(\d{1,8}),(\d{1,8})\](.*)$");
pattern!(KARAOKE_STAMP, r"\((\d{1,8}),(\d{1,8})(?:,\d{1,8})?\)");
pattern!(KARAOKE_INSIDE, r#"(?i)LyricContent\s*=\s*"([^"]*)""#);
pattern!(NUMBERED, r"&#(x[0-9a-fA-F]+|\d+);");

/// Some providers send text as web pages write it: `don&#x27;t`.
pub(super) fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let text = NUMBERED.replace_all(text, |found: &Captures| {
        let number = match found[1].strip_prefix('x') {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => found[1].parse().ok(),
        };
        match number.and_then(char::from_u32) {
            Some(c) => c.to_string(),
            None => found[0].to_owned(),
        }
    });
    let named = [
        ("&apos;", "'"),
        ("&quot;", "\""),
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    let text = text.into_owned();
    named
        .iter()
        .fold(text, |text, (name, sign)| text.replace(name, sign))
}

fn stamp(found: &Captures) -> i64 {
    let number = |i: usize| found[i].parse::<i64>().unwrap_or_default();
    let part = if found[3].len() == 3 { 1 } else { 10 };
    number(1) * 60_000 + number(2) * 1000 + number(3) * part
}

/// LRC, with words where it stamps them.
pub fn read(text: &str) -> Vec<Line> {
    let mut rows: Vec<(i64, bool, String)> = Vec::new();
    for raw in text.lines() {
        let Some(first) = FIRST_STAMP.find(raw) else {
            continue;
        };
        // [00:12.00][00:45.00]Chorus is one line sung twice.
        let (mut rest, mut stamps) = (&raw[first.start()..], Vec::new());
        while let Some(found) = LINE_STAMP.captures(rest) {
            stamps.push(stamp(&found));
            rest = &rest[found[0].len()..];
        }
        let left = rest.strip_prefix("<R>");
        let body = left.unwrap_or(rest).trim_end();
        rows.extend(stamps.iter().map(|at| (*at, left.is_some(), body.into())));
    }
    rows.sort_by_key(|row| row.0);
    let timed = rows.iter().any(|row| WORD_STAMP.is_match(&row.2));
    let next: Vec<Option<i64>> = (1..=rows.len())
        .map(|i| rows.get(i).map(|row| row.0))
        .collect();
    let mut lines = Vec::new();
    for ((from, right, body), next) in rows.into_iter().zip(next) {
        let words = by_words(&body, next);
        let line = match words.is_empty() {
            true => Line::plain(from, unescape(WORD_STAMP.replace_all(&body, "").trim())),
            false => Line::sung(from, words),
        };
        // A blank row ends the line above; only a long one is a break worth showing.
        let short = next.is_some_and(|next| next - from < LEAST_GAP);
        if !line.is_gap() || (!timed && !short) {
            lines.push(Line { right, ..line });
        }
    }
    if timed {
        return with_gaps(lines);
    }
    if lines
        .first()
        .is_some_and(|line| !line.is_gap() && line.from >= LEAST_GAP)
    {
        lines.insert(0, Line::default());
    }
    lines
}

fn by_words(body: &str, next_line: Option<i64>) -> Vec<Word> {
    let found: Vec<(i64, usize, usize)> = WORD_STAMP
        .captures_iter(body)
        .filter_map(|found| {
            let whole = found.get(0)?;
            Some((stamp(&found), whole.start(), whole.end()))
        })
        .collect();
    let runs: Vec<Run> = (0..found.len())
        .map(|i| {
            let (from, _, start) = found[i];
            let next = found.get(i + 1);
            Run {
                from,
                to: next.map_or(next_line.unwrap_or(from + TAIL), |next| next.0),
                raw: unescape(&body[start..next.map_or(body.len(), |next| next.1)]),
            }
        })
        .collect();
    words(&runs, false)
}

/// QQ Music puts the stamp after the word, NetEase before it.
pub fn read_karaoke(text: &str) -> Vec<Line> {
    let inside = KARAOKE_INSIDE.captures(text);
    let text = inside.map_or_else(|| text.to_owned(), |found| unescape(&found[1]));
    let mut lines = Vec::new();
    for raw in text.lines() {
        let Some(found) = KARAOKE_LINE.captures(raw.trim()) else {
            continue;
        };
        let number = |i: usize| found[i].parse::<i64>().unwrap_or_default();
        let (from, length, body) = (number(1), number(2), &found[3]);
        let stamps: Vec<Captures> = KARAOKE_STAMP.captures_iter(body).collect();
        let Some((first, last)) = stamps.first().zip(stamps.last()) else {
            continue;
        };
        let ends = |found: &Captures| found.get(0).map_or(0..0, |whole| whole.range());
        // Whichever side has the words: text before the first stamp, or after the last.
        let after = body[..ends(first).start].len() <= body[ends(last).end..].len();
        let runs: Vec<Run> = (0..stamps.len())
            .map(|i| {
                let (own, stamp) = (ends(&stamps[i]), &stamps[i]);
                let from = stamp[1].parse::<i64>().unwrap_or_default();
                let words = if after {
                    own.end
                        ..stamps
                            .get(i + 1)
                            .map_or(body.len(), |next| ends(next).start)
                } else {
                    i.checked_sub(1).map_or(0, |i| ends(&stamps[i]).end)..own.start
                };
                Run {
                    from,
                    to: from + stamp[2].parse::<i64>().unwrap_or_default(),
                    raw: unescape(&body[words]),
                }
            })
            .collect();
        let words = words(&runs, false);
        if words.is_empty() {
            continue;
        }
        let whole = unescape(&KARAOKE_STAMP.replace_all(body, ""));
        lines.push(Line {
            text: whole.trim().to_owned(),
            until: (length > 0).then_some(from + length),
            ..Line::sung(from, words)
        });
    }
    lines.sort_by_key(|line| line.from);
    with_gaps(lines)
}

/// Words without any times.
pub fn read_plain(text: &str) -> Vec<Line> {
    pattern!(MISS, r"(?i)\b(?:lyrics? (?:not found|unavailable)|error)\b");
    pattern!(TAG, r"^\[[A-Za-z]+:.*\]$");
    if MISS.is_match(text) {
        return Vec::new();
    }
    let rows = text.lines().map(str::trim);
    rows.filter(|row| !row.is_empty() && !TAG.is_match(row))
        .map(|row| Line::plain(0, row))
        .collect()
}

/// `mm:ss.cc`, as version 2 writes LRC.
fn write_stamp(ms: i64) -> String {
    let ms = ms.max(0);
    let (minutes, seconds, centis) = (ms / 60_000, ms % 60_000 / 1000, ms % 1000 / 10);
    format!("{minutes:02}:{seconds:02}.{centis:02}")
}

fn write_words(words: &[Word]) -> String {
    let stamped = words
        .iter()
        .map(|w| format!("<{}>{}", write_stamp(w.from()), w.text()));
    stamped.collect::<Vec<_>>().join(" ")
}

/// LRC as version 2's `writeLrc` writes it: words stamped where they were timed, the
/// answering vocal in brackets after the line, and plain text when nothing is timed.
pub fn write(lines: &[Line]) -> String {
    let sung: Vec<&Line> = lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
    let timed = sung.iter().any(|l| l.from > 0 || !l.words.is_empty());
    if !timed {
        let texts: Vec<&str> = sung.iter().map(|l| l.text.trim()).collect();
        return texts.join("\n");
    }
    let rows = sung.iter().map(|line| {
        let stamp = write_stamp(line.from);
        let backing = line.backing.as_deref();
        if line.words.is_empty() {
            return match backing {
                Some(backing) => format!("[{stamp}]{} ({})", line.text, backing.text),
                None => format!("[{stamp}]{}", line.text),
            };
        }
        let backing = match backing {
            Some(b) if !b.words.is_empty() => format!(" ({})", write_words(&b.words)),
            Some(b) if !b.text.is_empty() => format!(" ({})", b.text),
            _ => String::new(),
        };
        format!("[{stamp}]{}{backing}", write_words(&line.words))
    });
    rows.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_what_it_reads() {
        let text = "[00:27.39]<00:27.39>I <00:27.54>been\n[01:30.05]Plain line";
        let lines = read(text);
        assert_eq!(write(&lines), text);
        assert_eq!(write(&[Line::plain(0, "a"), Line::plain(0, " ")]), "a");
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn reads_stamped_words() {
        let lines =
            read("[00:27.39]<00:27.39>I <00:27.54>been <00:27.74>tryna\n[00:30.00]<00:30.00>call");
        assert_eq!(texts(&lines), ["", "I been tryna", "call"]);
        let last = &lines[1].words[2];
        assert_eq!((last.from(), last.to()), (27740, 30000));
    }

    #[test]
    fn sings_a_line_at_each_of_its_stamps() {
        let lines = read("[00:12.00][00:45.00]chorus\n[00:20.00]verse");
        let sung: Vec<_> = lines[1..].iter().map(|line| line.from).collect();
        assert_eq!(texts(&lines), ["", "chorus", "verse", "chorus"]);
        assert_eq!(sung, [12_000, 20_000, 45_000]);
    }

    #[test]
    fn drops_tags_and_short_breaks() {
        let lines = read("[ar:Someone]\n[00:01.00]one\n[00:02.00]\n[00:03.50]two");
        assert_eq!(texts(&lines), ["one", "two"]);
    }

    #[test]
    fn reads_both_kinds_of_karaoke() {
        let before = read_karaoke("[1000,2000](1000,500,0)Hel(1500,500,0)lo (2000,1000,0)there");
        let after = read_karaoke("[1000,2000]Hel(1000,500)lo (1500,500)there(2000,1000)");
        assert_eq!(before, after);
        assert_eq!(texts(&before), ["Hello there"]);
        assert_eq!((before[0].from, before[0].until), (1000, Some(3000)));
    }

    #[test]
    fn unescapes_only_real_characters() {
        assert_eq!(unescape("don&#x27;t &amp; won&#39;t"), "don't & won't");
        assert_eq!(unescape("&#x110000; &#128293;"), "&#x110000; 🔥");
    }
}
