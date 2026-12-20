//! Japanese kana in Latin letters, for a title one catalogue writes in the other script.

use std::{collections::HashMap, sync::LazyLock};

static KANA: LazyLock<HashMap<char, &'static str>> = LazyLock::new(|| {
    "あa いi うu えe おo かka きki くku けke こko がga ぎgi ぐgu げge ごgo \
     さsa しshi すsu せse そso ざza じji ずzu ぜze ぞzo たta ちchi つtsu てte とto \
     だda ぢji づzu でde どdo なna にni ぬnu ねne のno はha ひhi ふfu へhe ほho \
     ばba びbi ぶbu べbe ぼbo ぱpa ぴpi ぷpu ぺpe ぽpo まma みmi むmu めme もmo \
     やya ゆyu よyo らra りri るru れre ろro わwa をwo んn ゔvu \
     ぁa ぃi ぅu ぇe ぉo ゃya ゅyu ょyo ゎwa ゕka ゖke"
        .split_whitespace()
        .filter_map(|pair| {
            let kana = pair.chars().next()?;
            Some((kana, &pair[kana.len_utf8()..]))
        })
        .collect()
});

/// Katakana as hiragana.
fn hiragana(c: char) -> char {
    match c {
        '\u{30a1}'..='\u{30f6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    }
}

#[derive(Default)]
struct Writer {
    out: String,
    /// A small っ doubles the next consonant.
    doubled: bool,
    vowel: Option<char>,
}

impl Writer {
    fn add(&mut self, sound: &str) {
        if std::mem::take(&mut self.doubled) {
            self.out.push(match sound.get(..2) {
                Some("ch") => 't',
                _ => sound.chars().next().unwrap_or_default(),
            });
        }
        self.out.push_str(sound);
        self.vowel = sound.chars().rev().find(|c| "aeiou".contains(*c));
    }
}

/// A small kana changes the vowel of the sound before it.
fn glide(sound: &str, small: &str) -> String {
    let stems = [("shi", "sh"), ("chi", "ch"), ("tsu", "ts"), ("fu", "f")];
    let stems = stems.into_iter().chain([("ji", "j"), ("zu", "z")]);
    let stem = stems
        .into_iter()
        .find(|(whole, _)| sound.starts_with(whole));
    let stem = stem.map_or(&sound[..sound.len() - 1], |(_, stem)| stem);
    let small = match stem {
        "sh" | "ch" | "j" => small.trim_start_matches('y'),
        _ => small,
    };
    format!("{stem}{small}")
}

pub fn romaji(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    let sound = |at: usize| {
        let kana = hiragana(*letters.get(at)?);
        Some((kana, *KANA.get(&kana)?))
    };
    let mut writer = Writer::default();
    let mut at = 0;
    while let Some(&letter) = letters.get(at) {
        match (hiragana(letter), sound(at)) {
            ('っ', _) => writer.doubled = true,
            ('ー', _) => writer.out.extend(writer.vowel),
            ('ん', _) => {
                let next = sound(at + 1).map_or("", |(_, sound)| sound);
                writer.add(if next.starts_with(['b', 'm', 'p']) {
                    "m"
                } else {
                    "n"
                });
            }
            (_, Some((_, first))) => match sound(at + 1) {
                Some(('ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゃ' | 'ゅ' | 'ょ', small)) => {
                    writer.add(&glide(first, small));
                    at += 1;
                }
                _ => writer.add(first),
            },
            _ => {
                writer.out.push(letter);
                writer.vowel = None;
                writer.doubled = false;
            }
        }
        at += 1;
    }
    writer.out
}

#[cfg(test)]
mod tests {
    use super::romaji;

    #[test]
    fn writes_kana_in_latin_letters() {
        let cases = [
            ("コイコガレ", "koikogare"),
            ("しゃしん", "shashin"),
            ("がっこう", "gakkou"),
            ("マッチャ", "matcha"),
            ("センパイ", "sempai"),
            ("ルール", "ruuru"),
        ];
        for (kana, latin) in cases {
            assert_eq!(romaji(kana), latin);
        }
    }
}
