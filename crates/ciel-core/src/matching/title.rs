//! Splits a title into the words that identify the song, the marks of a different
//! version, and extras such as a film's name.

use std::{collections::BTreeSet, sync::LazyLock};

use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use regex::Regex;

use super::romaji::romaji;

/// How many brackets in brackets, or parts after a dash, are looked at.
const PASSES: usize = 3;

/// Both titles must have them, or neither.
const TAKES: &str = " remix remixes rmx refix flip bootleg mashup medley \
    live concert unplugged acoustic instrumental karaoke \
    vocals vocal acapella acappella backing stems stem \
    cover demo reprise remake rework extended edit \
    version mix dub vip session sessions \
    sped slowed reverb nightcore lofi orchestral symphonic \
    part pt chapter \
    カバー カラオケ リミックス ライブ アコースティック \
    インスト バージョン 歌ってみた 踊ってみた 弾いてみた \
    翻唱 现场 混音 커버 라이브 리믹스 ";
/// Versions that are also written after the title without brackets.
const LAST_TAKES: &str = " instrumental karaoke acapella acappella remix rmx nightcore ";
pub const NO_VOCALS: &str = " instrumental karaoke acapella acappella backing stems stem ";
/// The plain song by another name.
const PLAIN: &str = " albumversion originalversion originalmix singleversion \
    radioversion radioedit stereoversion monoversion \
    studioversion fullversion standardversion explicitversion \
    deluxeversion originaltrack ";
const NOISE: &str = " official video audio lyrics lyric lyrical visualizer \
    song songs full music the and from feat ft \
    featuring with new latest free download remaster \
    remastered explicit clean bonus track deluxe original \
    album single hd hq 4k mp3 ";
const LAST_NOISE: &str = " song songs video audio lyrics lyric lyrical \
    official full hd hq 4k mp3 ost soundtrack ";

pub fn is_in(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|known| known == word)
}

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        pub static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("it is fixed"));
    };
}
pattern!(BRACKETS, r"[(\[]([^()\[\]]*)[)\]]");
pattern!(DASH, r"\s+[-–—|]+\s+");
pattern!(GUESTS, r"(?-u:\b)(feat|ft|featuring|with)(?-u:\b).*");
pattern!(
    ARTIST_SPLIT,
    r"\s*(?:[,&/;·|、，×]|(?-u:\b)(?:and|x|vs\.?|feat\.?|ft\.?|featuring|with)(?-u:\b))\s*"
);
pattern!(OPENING, "[「『【〈《〔［｛]");
pattern!(CLOSING, "[」』】〉》〕］｝]");
pattern!(MARKS, r"[\s!-/:-@\[-`{-~・～〜ー]+");
pattern!(
    CJK,
    r"[\u{3040}-\u{30ff}\u{4e00}-\u{9fff}\u{ac00}-\u{d7af}]"
);
pattern!(LATIN, r"\p{Latin}");
pattern!(ACCENTS, r"\p{Mn}");

#[derive(Debug, Default)]
pub struct Title {
    pub words: Vec<String>,
    /// The words run together, or the whole title where a script has no spaces.
    pub core: String,
    pub takes: BTreeSet<String>,
    /// Everything else that was beside the title.
    pub aside: Vec<String>,
}

pub fn normalize(text: &str) -> String {
    let text = ComposingNormalizerBorrowed::new_nfkc().normalize(text);
    let text = text.to_lowercase().replace('&', " and ");
    let text = OPENING.replace_all(&text, "(");
    CLOSING.replace_all(&text, ")").into_owned()
}

/// Latin letters without their accents. Other scripts keep theirs, which change the word.
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars() {
        let mut letter = [0; 4];
        match &*c.encode_utf8(&mut letter) {
            "ı" => folded.push('i'),
            letter if !c.is_ascii() && LATIN.is_match(letter) => {
                let apart = DecomposingNormalizerBorrowed::new_nfd().normalize(letter);
                folded.push_str(&ACCENTS.replace_all(&apart, ""));
            }
            _ => folded.push(c),
        }
    }
    folded
}

pub fn words(text: &str) -> impl Iterator<Item = String> {
    let pieces = text.split(|c: char| c.is_whitespace() || ".·~〜".contains(c));
    let words = pieces.map(|piece| {
        let letters = piece.chars().filter(|c| c.is_alphanumeric());
        letters.collect::<String>()
    });
    words.filter(|word| !word.is_empty())
}

/// Whether there is a real word in Latin letters.
pub fn has_latin(text: &str) -> bool {
    words(text).any(|word| {
        let lists = [TAKES, NOISE, LAST_NOISE];
        word.contains(|c: char| c.is_ascii_alphanumeric())
            && !lists.iter().any(|list| is_in(list, &word))
    })
}

fn is_artist(text: &str, artist: &str) -> bool {
    let credited: Vec<String> = words(&normalize(artist)).collect();
    let mut named = words(text).peekable();
    named.peek().is_some() && named.all(|word| credited.contains(&word))
}

impl Title {
    pub fn read(raw: &str, artist: &str) -> Self {
        let mut title = Self::default();
        let mut text = normalize(raw);
        for _ in 0..PASSES {
            let inside = BRACKETS.captures_iter(&text);
            inside.for_each(|found| title.sort(&found[1]));
            text = BRACKETS.replace_all(&text, " ").into_owned();
        }
        if let Some(open) = text.find(['(', '[']) {
            title.sort(&text[open..]);
            text.truncate(open);
        }
        for _ in 0..PASSES {
            let Some(dash) = DASH.find(&text) else { break };
            let (head, tail) = (&text[..dash.start()], &text[dash.end()..]);
            let other_script = !has_latin(head) && has_latin(tail) && !is_artist(tail, artist);
            let (kept, aside) = match is_artist(head, artist) || other_script {
                true => (tail, head),
                false => (head, tail),
            };
            title.sort(aside);
            text = kept.to_owned();
        }
        let text = GUESTS.replace_all(&text, " ");
        title.words = words(&text).filter(|word| word != "and").collect();
        while title.words.len() > 1 {
            let last = title.words.last().map_or("", |word| word.as_str());
            if is_in(LAST_TAKES, last) {
                title.takes.insert(last.to_owned());
            } else if !is_in(LAST_NOISE, last) {
                break;
            }
            title.words.pop();
        }
        title.core = match CJK.is_match(&text) {
            true => MARKS.replace_all(&text, "").into_owned(),
            false => fold(&title.words.concat()),
        };
        title
    }

    /// Files what was beside the title.
    fn sort(&mut self, aside: &str) {
        let words: Vec<String> = words(aside).collect();
        if is_in(PLAIN, &words.concat()) {
            return;
        }
        let takes = words.iter().filter(|word| is_in(TAKES, word)).cloned();
        let takes: Vec<String> = takes.collect();
        if takes.is_empty() {
            // One Chinese, Japanese or Korean letter can be a whole title.
            let says = |word: &String| {
                (word.chars().count() > 2 || CJK.is_match(word)) && !is_in(NOISE, word)
            };
            self.aside.extend(words.into_iter().filter(says));
        }
        self.takes.extend(takes);
    }

    /// The other title, as far as the words go.
    pub fn is_like(&self, other: &Self) -> bool {
        let (a, b) = (&self.core, &other.core);
        let long = |core: &str| core.chars().count() > 3;
        let within = || long(a) && long(b) && (a.contains(b.as_str()) || b.contains(a.as_str()));
        a == b || romaji(a) == romaji(b) || self.translates(other) || within()
    }

    /// Whether one has in brackets what the other is called in its own script: "愛 (Love)".
    fn translates(&self, other: &Self) -> bool {
        let cjk = |core: &str| CJK.is_match(core) && !has_latin(core);
        let apart = (cjk(&self.core) && has_latin(&other.core))
            || (cjk(&other.core) && has_latin(&self.core));
        let says = |one: &Self, core: &str| fold(&one.aside.concat()) == core;
        apart && (says(self, &other.core) || says(other, &self.core))
    }

    pub fn to_search(&self) -> String {
        let words = self.words.iter().chain(&self.takes);
        words.map(String::as_str).collect::<Vec<_>>().join(" ")
    }
}
