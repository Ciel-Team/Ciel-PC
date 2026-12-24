//! The genres and moods Studio knows, and how lively each mood is. Matches the phone app.

use std::sync::LazyLock;

pub(crate) const GENRES: &[&str] = &[
    "alternative r&b",
    "alternative rnb",
    "alt r&b",
    "alt rnb",
    "contemporary r&b",
    "neo soul",
    "neo-soul",
    "r&b",
    "rnb",
    "soul",
    "funk",
    "disco",
    "nu disco",
    "uk garage",
    "2-step",
    "speed garage",
    "garage",
    "grime",
    "uk drill",
    "drill",
    "dubstep",
    "future garage",
    "bass music",
    "drum and bass",
    "drum & bass",
    "dnb",
    "jungle",
    "liquid funk",
    "breakbeat",
    "breaks",
    "deep house",
    "tech house",
    "progressive house",
    "afro house",
    "amapiano",
    "house",
    "techno",
    "minimal techno",
    "trance",
    "electro",
    "electronica",
    "electronic",
    "edm",
    "idm",
    "ambient",
    "downtempo",
    "trip hop",
    "trip-hop",
    "chillwave",
    "synthwave",
    "vaporwave",
    "lo-fi",
    "lofi",
    "lo fi",
    "chillhop",
    "future bass",
    "electronic soul",
    "atmospheric electronic soul",
    "hyperpop",
    "phonk",
    "hip hop",
    "hip-hop",
    "rap",
    "boom bap",
    "trap",
    "cloud rap",
    "conscious rap",
    "jazz rap",
    "indie pop",
    "indie rock",
    "indie folk",
    "indie",
    "dream pop",
    "shoegaze",
    "bedroom pop",
    "art pop",
    "synth pop",
    "synthpop",
    "pop",
    "k-pop",
    "j-pop",
    "c-pop",
    "city pop",
    "latin pop",
    "reggaeton",
    "afrobeats",
    "afrobeat",
    "dancehall",
    "reggae",
    "dub",
    "rock",
    "alternative rock",
    "alternative",
    "post-punk",
    "punk",
    "pop punk",
    "emo",
    "grunge",
    "metal",
    "metalcore",
    "post-rock",
    "math rock",
    "folk",
    "americana",
    "country",
    "bluegrass",
    "singer-songwriter",
    "acoustic",
    "jazz",
    "nu jazz",
    "jazz fusion",
    "smooth jazz",
    "bossa nova",
    "blues",
    "gospel",
    "classical",
    "neoclassical",
    "piano",
    "orchestral",
    "soundtrack",
    "film score",
    "video game music",
    "bollywood",
    "arabic",
    "turkish",
    "french pop",
    "chanson",
    "latin",
    "salsa",
    "cumbia",
    "flamenco",
];

pub(super) const MOODS: &[(&str, f32)] = &[
    ("late-night drive", 0.4),
    ("late night drive", 0.4),
    ("late-night", 0.3),
    ("late night", 0.3),
    ("night drive", 0.45),
    ("drive", 0.5),
    ("driving", 0.55),
    ("road trip", 0.6),
    ("rainy", 0.25),
    ("rain", 0.25),
    ("night", 0.35),
    ("midnight", 0.3),
    ("sunset", 0.4),
    ("sunrise", 0.35),
    ("morning", 0.4),
    ("summer", 0.65),
    ("winter", 0.3),
    ("autumn", 0.3),
    ("mellow", 0.2),
    ("chill", 0.25),
    ("calm", 0.15),
    ("relaxing", 0.15),
    ("relaxed", 0.2),
    ("soft", 0.2),
    ("gentle", 0.15),
    ("sleep", 0.05),
    ("sleepy", 0.1),
    ("study", 0.25),
    ("focus", 0.3),
    ("dreamy", 0.25),
    ("hazy", 0.25),
    ("atmospheric", 0.3),
    ("ethereal", 0.2),
    ("cinematic", 0.45),
    ("moody", 0.35),
    ("dark", 0.45),
    ("melancholic", 0.25),
    ("melancholy", 0.25),
    ("sad", 0.2),
    ("heartbreak", 0.3),
    ("nostalgic", 0.35),
    ("romantic", 0.3),
    ("sensual", 0.35),
    ("sexy", 0.4),
    ("warm", 0.35),
    ("warm vocals", 0.35),
    ("deep bass", 0.55),
    ("bass-heavy", 0.6),
    ("groovy", 0.6),
    ("funky", 0.65),
    ("smooth", 0.35),
    ("uplifting", 0.65),
    ("happy", 0.7),
    ("feel good", 0.7),
    ("feel-good", 0.7),
    ("upbeat", 0.75),
    ("bright", 0.65),
    ("sunny", 0.65),
    ("energetic", 0.85),
    ("hype", 0.9),
    ("intense", 0.9),
    ("aggressive", 0.95),
    ("angry", 0.9),
    ("hard", 0.85),
    ("party", 0.85),
    ("dance", 0.8),
    ("dancey", 0.8),
    ("club", 0.85),
    ("workout", 0.9),
    ("gym", 0.9),
    ("running", 0.85),
    ("epic", 0.8),
    ("anthemic", 0.8),
    ("euphoric", 0.85),
];

/// Longest first, so "deep house" is found before "house".
fn longest_first(words: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    let mut words: Vec<_> = words.collect();
    words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    words
}

static GENRE_ORDER: LazyLock<Vec<&str>> = LazyLock::new(|| longest_first(GENRES.iter().copied()));
static MOOD_ORDER: LazyLock<Vec<&str>> =
    LazyLock::new(|| longest_first(MOODS.iter().map(|(m, _)| *m)));

pub fn genres_in(text: &str) -> Vec<String> {
    find(text, &GENRE_ORDER)
}

pub fn moods_in(text: &str) -> Vec<String> {
    find(text, &MOOD_ORDER)
}

pub fn energy_of(mood: &str) -> Option<f32> {
    let mood = mood.to_lowercase();
    MOODS.iter().find(|(m, _)| *m == mood).map(|(_, e)| *e)
}

/// The moods' average liveliness, if any is known.
pub fn energy_of_all(moods: &[String]) -> Option<f32> {
    let known: Vec<f32> = moods.iter().filter_map(|m| energy_of(m)).collect();
    (!known.is_empty()).then(|| known.iter().sum::<f32>() / known.len() as f32)
}

/// Whether `text[at..at + len]` stands as a word: no letter or digit either side.
fn alone(text: &str, at: usize, len: usize) -> bool {
    let before = text[..at].chars().next_back();
    let after = text[at + len..].chars().next();
    ![before, after]
        .into_iter()
        .flatten()
        .any(char::is_alphanumeric)
}

/// Each phrase found as a whole word, each stretch of text counted once, in the order written.
fn find(text: &str, phrases: &[&str]) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut rest = format!(" {lower} ");
    let mut found = Vec::new();
    for phrase in phrases {
        let mut hit = false;
        let mut from = 0;
        while let Some(at) = rest[from..].find(phrase).map(|at| at + from) {
            if alone(&rest, at, phrase.len()) {
                rest.replace_range(at..at + phrase.len(), &" ".repeat(phrase.len()));
                hit = true;
            }
            from = at + phrase.len();
        }
        if hit {
            found.push((*phrase).to_owned());
        }
    }
    found.sort_by_key(|f| lower.find(f.as_str()).unwrap_or(usize::MAX));
    found
}
