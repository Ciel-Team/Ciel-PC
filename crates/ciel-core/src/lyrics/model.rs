//! The lyrics format used inside Ciel, whatever the provider sent. Times are in
//! milliseconds from the start of the song.

use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;

/// Shorter breaks aren't worth interrupting the lines for.
pub(super) const LEAST_GAP: i64 = 4000;

/// One separately sung piece of a word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub from: i64,
    pub to: i64,
    pub text: String,
}

/// One part, or several where a provider split a long word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word(pub Vec<Part>);

impl Word {
    pub fn text(&self) -> String {
        self.0.iter().map(|part| part.text.as_str()).collect()
    }

    pub fn from(&self) -> i64 {
        self.0.first().map_or(0, |part| part.from)
    }

    pub fn to(&self) -> i64 {
        let ends = self.0.iter().map(|part| part.to);
        ends.max().unwrap_or_default().max(self.from())
    }
}

/// No text means a break without singing. Words only where the provider timed them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub from: i64,
    pub text: String,
    pub words: Vec<Word>,
    /// When the line ends, where a provider without words says so.
    pub until: Option<i64>,
    /// The answering vocal, shown under the line.
    pub backing: Option<Box<Line>>,
    /// Sung from the other side, as in a duet.
    pub right: bool,
}

impl Line {
    pub fn plain(from: i64, text: impl Into<String>) -> Self {
        Self {
            from,
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn sung(from: i64, words: Vec<Word>) -> Self {
        let texts: Vec<String> = words.iter().map(Word::text).collect();
        Self {
            from: words.first().map_or(from, |word| word.from().min(from)),
            text: texts.join(" "),
            words,
            ..Self::default()
        }
    }

    pub fn is_gap(&self) -> bool {
        self.text.is_empty()
    }

    /// When the singing stops, answering vocal included, if anything says so.
    pub fn end(&self) -> Option<i64> {
        let lead = self.words.last().map(Word::to).or(self.until)?;
        let backing = self.backing.as_ref().and_then(|line| line.end());
        Some(lead.max(backing.unwrap_or(lead)))
    }
}

/// A stamped piece as the provider wrote it, spaces untouched.
pub(super) struct Run {
    pub from: i64,
    pub to: i64,
    pub raw: String,
}

/// Chinese, Japanese and Thai don't put spaces between words.
fn unspaced(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{3040}'..='\u{30ff}' | '\u{3000}'..='\u{303f}'
        | '\u{ff00}'..='\u{ffef}' | '\u{0e00}'..='\u{0e7f}')
}

/// Joins pieces into words: a piece with no space after it, and none before the next, is
/// the start of a longer word. A line with no spaces at all does not show where words
/// end, unless `spaced` says this provider always adds them.
pub(super) fn words(runs: &[Run], spaced: bool) -> Vec<Word> {
    let glue = spaced || runs.iter().any(|run| run.raw.contains(char::is_whitespace));
    let mut words: Vec<Word> = Vec::new();
    let mut open = false;
    for run in runs {
        let text = run.raw.trim();
        let (Some(first), Some(before)) = (text.chars().next(), run.raw.chars().next()) else {
            open = false;
            continue;
        };
        let part = Part {
            from: run.from,
            to: run.to.max(run.from),
            text: text.to_owned(),
        };
        let last = words.last_mut().filter(|word| {
            let end = word.0.last().and_then(|part| part.text.chars().last());
            let solid = end.is_some_and(unspaced) || unspaced(first);
            open && glue && !before.is_whitespace() && !solid
        });
        match last {
            Some(word) => word.0.push(part),
            None => words.push(Word(vec![part])),
        }
        open = !run.raw.ends_with(char::is_whitespace);
    }
    words
}

/// Adds a blank line for each long break, where a line says when its singing stops.
pub(super) fn with_gaps(lines: Vec<Line>) -> Vec<Line> {
    let mut all = Vec::with_capacity(lines.len());
    if lines.first().is_some_and(|line| line.from >= LEAST_GAP) {
        all.push(Line::default());
    }
    let starts: Vec<i64> = lines.iter().map(|line| line.from).collect();
    for (i, line) in lines.into_iter().enumerate() {
        let (from, end) = (line.from, line.end());
        all.push(line);
        if let (Some(end), Some(next)) = (end, starts.get(i + 1))
            && next - end >= LEAST_GAP
            && end > from
        {
            all.push(Line::plain(end, ""));
        }
    }
    all
}

/// Where a bracket that closes the text opens, unless it holds all of it.
fn bracket(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, c) in text.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (c == '(' && at > 0).then_some(at);
        }
    }
    None
}

/// Makes a closing "(answer)" the line's answering vocal.
pub(super) fn with_backing(mut line: Line) -> Line {
    if line.backing.is_some() {
        return line;
    }
    let Some(open) = bracket(&line.text) else {
        return line;
    };
    let (lead, answer) = (line.text[..open].trim_end(), line.text[open..].trim());
    if lead.is_empty() || !answer.contains(char::is_alphanumeric) {
        return line;
    }
    let mut backing = Line::plain(line.from, answer);
    let lead = lead.to_owned();
    if line.words.is_empty() {
        backing.until = line.until;
    } else {
        // Only where the bracket starts a word of its own.
        let starts = line.words.iter().scan(0, |at, word| {
            let start = *at;
            *at += word.text().len() + 1;
            Some(start)
        });
        let Some(split) = starts.into_iter().position(|at| at == open) else {
            return line;
        };
        backing = Line::sung(i64::MAX, line.words.split_off(split));
    }
    line.text = lead;
    line.backing = Some(Box::new(backing));
    line
}

/// Decides which lines go on the right. The side changes with the singer. Lines sung
/// together stay left, and a song almost entirely on the right is flipped.
pub(super) fn sides(singers: &[Option<String>], types: &HashMap<String, String>) -> Vec<bool> {
    let (mut right, mut last, mut placed) = (false, None::<&str>, 0);
    let mut sides: Vec<bool> = Vec::with_capacity(singers.len());
    for singer in singers {
        let Some(singer) = singer else {
            sides.push(false);
            continue;
        };
        placed += 1;
        let kind = types
            .get(singer)
            .map_or(singer.as_str(), |kind| kind.as_str());
        if matches!(kind, "group" | "v1000") {
            sides.push(false);
            continue;
        }
        match last {
            None => right = matches!(kind, "other" | "v2000"),
            Some(last) if last != singer => right = !right,
            _ => {}
        }
        last = Some(singer);
        sides.push(right);
    }
    let rights = sides.iter().filter(|right| **right).count();
    if placed > 0 && rights * 100 >= placed * 85 {
        sides.iter_mut().for_each(|right| *right = !*right);
    }
    sides
}

/// KuGou's and QQ's "pure music, please enjoy", in place of lyrics.
pub(super) fn is_notice(lines: &[Line]) -> bool {
    static NOTICE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("纯音乐.*欣赏").expect("it is fixed"));
    let mut sung = lines
        .iter()
        .filter(|line| !line.text.trim().is_empty())
        .peekable();
    sung.peek().is_some() && sung.all(|line| NOTICE.is_match(&line.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_an_answer_off_its_line() {
        let line = Line::plain(1000, "I'm foolishly patient (Foolishly patient)");
        let line = with_backing(line);
        assert_eq!(line.text, "I'm foolishly patient");
        assert_eq!(line.backing.unwrap().text, "(Foolishly patient)");
        let whole = Line::plain(0, "(All of it)");
        assert_eq!(with_backing(whole.clone()), whole);
    }

    #[test]
    fn glues_syllables_but_not_chinese() {
        let run = |raw: &str| Run {
            from: 0,
            to: 1,
            raw: raw.into(),
        };
        let texts = |runs: &[Run]| {
            words(runs, false)
                .iter()
                .map(Word::text)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            texts(&[run("Hel"), run("lo "), run("you")]),
            ["Hello", "you"]
        );
        assert_eq!(
            texts(&[run("你"), run("好 "), run("吗")]),
            ["你", "好", "吗"]
        );
    }
}
