//! The app's words in the computer's language. Each English phrase is its own key, so a phrase a
//! language has no translation for shows in English. Phrases that take values name them in
//! braces, such as `{count} songs`, and are filled in with [`fill`].

use std::{collections::HashMap, sync::LazyLock};

/// Every language Ciel speaks besides English: its tag and its words, English phrase to translation.
const LANGUAGES: [(&str, &str); 20] = [
    ("de", include_str!("../locales/de.json")),
    ("es", include_str!("../locales/es.json")),
    ("fa", include_str!("../locales/fa.json")),
    ("fr", include_str!("../locales/fr.json")),
    ("he", include_str!("../locales/he.json")),
    ("hi", include_str!("../locales/hi.json")),
    ("id", include_str!("../locales/id.json")),
    ("it", include_str!("../locales/it.json")),
    ("ja", include_str!("../locales/ja.json")),
    ("ko", include_str!("../locales/ko.json")),
    ("pl", include_str!("../locales/pl.json")),
    ("pt", include_str!("../locales/pt.json")),
    ("ru", include_str!("../locales/ru.json")),
    ("sv", include_str!("../locales/sv.json")),
    ("th", include_str!("../locales/th.json")),
    ("tr", include_str!("../locales/tr.json")),
    ("vi", include_str!("../locales/vi.json")),
    ("zh", include_str!("../locales/zh.json")),
    ("zh-HK", include_str!("../locales/zh-HK.json")),
    ("zh-TW", include_str!("../locales/zh-TW.json")),
];

/// The language picked from the computer's: its tag and its words.
static PICKED: LazyLock<Option<(&str, &str)>> =
    LazyLock::new(|| ciel_platform::locale::language().and_then(|tag| words_for(&tag)));

static WORDS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    PICKED
        .and_then(|(_, text)| serde_json::from_str(text).ok())
        .unwrap_or_default()
});

/// Which of [`LANGUAGES`] a tag such as `de-DE`, `zh-Hant-TW` or `zh-CN` reads in, if any.
fn words_for(tag: &str) -> Option<(&'static str, &'static str)> {
    let tag = tag.to_ascii_lowercase();
    let mut parts = tag.split('-');
    let wanted = match parts.next()? {
        "zh" => {
            let rest: Vec<&str> = parts.collect();
            if rest.contains(&"hk") || rest.contains(&"mo") {
                "zh-HK"
            } else if rest.contains(&"hant") || rest.contains(&"tw") {
                "zh-TW"
            } else {
                "zh"
            }
        }
        // Older systems still call Hebrew `iw`.
        "iw" => "he",
        language => language,
    };
    LANGUAGES.iter().find(|(name, _)| *name == wanted).copied()
}

/// `english` in the computer's language.
pub fn tr(english: &'static str) -> &'static str {
    WORDS.get(english).map_or(english, String::as_str)
}

/// `english` in the computer's language, each `{name}` in it replaced by its value.
pub fn fill(english: &'static str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
    values
        .iter()
        .fold(tr(english).to_owned(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), &value.to_string())
        })
}

/// The `lang` and `dir` of the page. Hebrew reads right to left; Persian keeps the English
/// layout, as the phone app does.
pub fn page_language() -> String {
    let name = PICKED.map_or("en", |(name, _)| name);
    let dir = if name == "he" { "rtl" } else { "ltr" };
    format!("lang=\"{name}\" dir=\"{dir}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&str> {
        let mut names: Vec<&str> = text
            .split('{')
            .skip(1)
            .filter_map(|part| part.split_once('}').map(|(name, _)| name))
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn every_language_reads_and_keeps_each_phrase_s_values() {
        for (name, text) in LANGUAGES {
            let words: HashMap<String, String> =
                serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            for (english, translated) in &words {
                assert!(
                    !translated.trim().is_empty(),
                    "{name}: {english:?} is empty"
                );
                assert_eq!(names(english), names(translated), "{name}: {english:?}");
            }
        }
    }

    #[test]
    fn a_language_tag_finds_its_words() {
        let is = |tag, name| {
            assert_eq!(words_for(tag).map(|(n, _)| n), Some(name), "{tag}");
        };
        is("de-DE", "de");
        is("pt-BR", "pt");
        is("zh-CN", "zh");
        is("zh-Hans-SG", "zh");
        is("zh-TW", "zh-TW");
        is("zh-Hant-TW", "zh-TW");
        is("zh-Hant-HK", "zh-HK");
        is("iw-IL", "he");
        assert_eq!(words_for("en-GB"), None);
        assert_eq!(words_for("nl-NL"), None);
    }

    /// The phrases account import brought are in every language.
    #[test]
    fn account_import_is_translated() {
        let phrases = [
            "Import from another service",
            "Sign in to {service}",
            "Ciel uses the {service} account you sign in to here.",
            "{place}: reading from {service}",
            "Imported from {service} with Ciel",
            "Disconnect",
            "Library Songs",
        ];
        for (name, text) in LANGUAGES {
            let words: HashMap<String, String> = serde_json::from_str(text).unwrap();
            for phrase in phrases {
                assert!(words.contains_key(phrase), "{name}: {phrase:?}");
            }
        }
    }

    #[test]
    fn values_are_filled_in() {
        assert_eq!(fill("{count} songs", &[("count", &3)]), "3 songs");
    }
}
