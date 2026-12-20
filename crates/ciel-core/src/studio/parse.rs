//! A description read into a brief by rules: the phone's `RuleIntentParser`.

use std::sync::LazyLock;

use regex::Regex;

use super::{Brief, Curve, DEFAULT_COUNT, Vocals, lexicon};

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("Studio's patterns are valid")
}

macro_rules! patterns {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| re($pattern));)*
    };
}

patterns! {
    NEXT_INSTRUCTION = r"(?i),\s*(?:start|starting|don't|do not|make|include|keep|mostly|end|ending|with|but|then|and then|no|avoid|i want|please|plus|also|gradually|build)\b";
    COUNT = r"\b(\d{1,3})\s*-?\s*(?:songs?|tracks?|tunes|bangers)\b";
    WORD_COUNT = r"\b(ten|fifteen|twenty|twenty-five|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|a hundred)\s*-?\s*(?:songs?|tracks?)\b";
    HOURS = r"\b(\d+(?:\.\d+)?)\s*-?\s*(?:hours?|hrs?|h)\b";
    WORD_HOURS = r"\b(an|a|one|two|three|four|five|six)\s+hours?\b";
    HALF_HOUR = r"\bhalf an hour\b";
    MINUTES = r"\b(\d{2,3})\s*-?\s*(?:minutes?|mins?)\b";
    DECADE = r"(?:\b|')((?:19|20)?\d0)'?s\b";
    AVOID = r"(?i)\b(avoid|avoiding|no|without|not|skip|except|exclude|excluding|don't (?:include|want|play)|nothing)\s+([^.;!?\n]+)";
    SEED = r"(?i)\b(like|similar to|in the style of|inspired by|such as|reminds? me of|artists like|vibes of)\s+([^.;!?\n]+)";
    NAMED = r#"(?i)\b(?:called|titled|named)\s+["“']?([^"”'.\n]{2,60})"#;
    FOR_A = r"(?i)\bfor (?:a|an|my|the)\s+([^.,;!?\n]+)";
    UNDERGROUND = r"\b(underground|obscure|deep cuts?|lesser[- ]known|hidden gems?|indie|unknown artists)\b";
    CHART_HITS = r"\b(chart|hits?|mainstream|top 40|popular|radio songs?)\b";
    MAINSTREAM = r"\b(hits|chart toppers|mainstream|top 40|popular|biggest songs)\b";
    DISCOVER = r"\b(discover|discoveries|new to me|haven't heard|never heard|fresh finds|surprise me|new artists)\b";
    FAMILIAR = r"\b(favou?rites|songs i know|familiar|classics i love|my top)\b";
    NO_REPEAT_ARTISTS = r"\b(don't|do not|no|without|avoid) repeat(ing)? (the )?artists?|\bno repeats?\b|\bone (song|track) per artist\b|\bdiverse artists\b";
    INSTRUMENTAL = r"\b(instrumental|no vocals|without vocals|no singing|no lyrics)\b";
    VOCAL = r"\b(vocals|singing|singer|voices?|sung)\b";
    CLEAN = r"\b(clean|no explicit|family[- ]friendly|kid[- ]friendly|no swearing)\b";
    EXPLICIT_WORDS = r"\b(explicit|swearing|cursing|profanity)\b";
    VARIANTS_OK = r"\b(remixes|live versions?|acoustic versions?|covers|edits)\s+(are\s+)?(ok|okay|fine|welcome|allowed|good)\b|\binclude (remixes|live versions?|covers)\b";
    BUILD = r"\b(build|building|builds|ramp(s|ing)? up|gradually|getting (more )?(intense|energetic)|start (slow|mellow|chill|calm|soft)|grow)\b";
    PEAK = r"\b(peak|climax|then (calm|cool) down|rise and fall|up and down|arc)\b";
    WIND_DOWN = r"\b(wind(ing)? down|cool(ing)? down|fall asleep|drift off|end (calm|mellow|soft|slow)|ease (off|out)|come down)\b";
    NAME_SPLIT = r"\s*(?:,|&|\band\b|\bor\b|/)\s*";
}

pub fn parse(prompt: &str) -> Brief {
    let text = format!(" {} ", prompt.to_lowercase().replace('’', "'"));
    let avoid_clauses: Vec<String> = AVOID
        .captures_iter(&text)
        .map(|m| clause(&m[2]).to_owned())
        .collect();
    let avoid_text = avoid_clauses.join(" , ");
    let wanted = avoid_clauses
        .iter()
        .fold(text.clone(), |acc, c| acc.replace(c.as_str(), " "));

    let genres = lexicon::genres_in(&wanted);
    let moods = lexicon::moods_in(&wanted);
    let is_name = |name: &String| {
        name.starts_with(char::is_uppercase)
            && lexicon::genres_in(&format!(" {} ", name.to_lowercase())).is_empty()
    };
    let seeds: Vec<String> = SEED
        .captures_iter(prompt)
        .flat_map(|m| names(clause(&m[2])))
        .filter(is_name)
        .collect();
    let original = prompt.replace('’', "'");
    let avoid_artists: Vec<String> = AVOID
        .captures_iter(&original)
        .flat_map(|m| names(clause(&m[2])))
        .filter(is_name)
        .collect();

    let mut notes = Vec::new();
    let (minutes, count) = (minutes(&text), count(&text));
    if minutes.is_some() && count.is_some() {
        notes.push("Both a song count and a length were given; using the length.".to_owned());
    }
    let mut underground: f32 = 0.5;
    let mut discovery: f32 = 0.5;
    if UNDERGROUND.is_match(&text) || CHART_HITS.is_match(&avoid_text) {
        underground = 0.85;
    }
    if MAINSTREAM.is_match(&wanted) {
        underground = 0.15;
    }
    if DISCOVER.is_match(&text) {
        discovery = 0.85;
    }
    if FAMILIAR.is_match(&text) {
        discovery = 0.15;
    }
    let max_per_artist = match NO_REPEAT_ARTISTS.is_match(&text) {
        true if text.contains("too often") => 2,
        true => 1,
        false => 3,
    };
    let vocals = if INSTRUMENTAL.is_match(&wanted) || avoid_text.contains("vocals") {
        Vocals::Instrumental
    } else if VOCAL.is_match(&wanted) {
        Vocals::Vocal
    } else {
        Vocals::Any
    };
    if genres.is_empty() && moods.is_empty() && seeds.is_empty() {
        notes.push("No genre, mood or artist was recognised; add one so the search has something to go on.".to_owned());
    }
    let mut avoid = lexicon::genres_in(&avoid_text);
    avoid.extend(lexicon::moods_in(&avoid_text));
    Brief {
        prompt: prompt.trim().to_owned(),
        title: title(prompt, &moods, &genres),
        count: count.unwrap_or(DEFAULT_COUNT),
        minutes,
        moods,
        genres,
        avoid,
        seed_artists: seeds,
        avoid_artists,
        era: era(&text),
        energy: energy(&text),
        discovery,
        underground,
        clean: CLEAN.is_match(&text) || EXPLICIT_WORDS.is_match(&avoid_text),
        vocals,
        allow_variants: VARIANTS_OK.is_match(&text),
        max_per_artist,
        notes,
    }
    .validated()
}

fn count(text: &str) -> Option<usize> {
    if let Some(m) = COUNT.captures(text) {
        return m[1].parse().ok();
    }
    let words = [
        ("ten", 10),
        ("fifteen", 15),
        ("twenty", 20),
        ("twenty-five", 25),
        ("thirty", 30),
        ("forty", 40),
        ("fifty", 50),
        ("sixty", 60),
        ("seventy", 70),
        ("eighty", 80),
        ("ninety", 90),
        ("hundred", 100),
        ("a hundred", 100),
    ];
    let m = WORD_COUNT.captures(text)?;
    words.iter().find(|(w, _)| *w == &m[1]).map(|(_, n)| *n)
}

fn minutes(text: &str) -> Option<u32> {
    if let Some(m) = HOURS.captures(text) {
        return m[1].parse::<f64>().ok().map(|h| (h * 60.0) as u32);
    }
    if let Some(m) = WORD_HOURS.captures(text) {
        let hours = ["a", "one", "two", "three", "four", "five", "six"]
            .iter()
            .position(|w| *w == &m[1]);
        return Some(hours.map_or(1, |h| h.max(1)) as u32 * 60);
    }
    if HALF_HOUR.is_match(text) {
        return Some(30);
    }
    MINUTES.captures(text).and_then(|m| m[1].parse().ok())
}

fn energy(text: &str) -> Curve {
    if WIND_DOWN.is_match(text) {
        Curve::WindDown
    } else if PEAK.is_match(text) {
        Curve::Peak
    } else if BUILD.is_match(text) {
        Curve::Build
    } else {
        Curve::Steady
    }
}

fn era(text: &str) -> Option<String> {
    let decade = DECADE.captures(text)?[1].to_owned();
    Some(match decade.len() {
        4 => format!("{decade}s"),
        _ if decade.starts_with(['0', '1']) => format!("20{decade}s"),
        _ => format!("19{decade}s"),
    })
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn title(prompt: &str, moods: &[String], genres: &[String]) -> String {
    if let Some(m) = NAMED.captures(prompt) {
        return m[1].trim().to_owned();
    }
    if let Some(m) = FOR_A.captures(prompt) {
        let phrase = m[1].trim().trim_end_matches(['.', ',', '!']);
        if (4..=40).contains(&phrase.chars().count()) {
            return capitalised(phrase);
        }
    }
    let words: Vec<&str> = moods
        .iter()
        .take(2)
        .chain(genres.iter().take(1))
        .map(String::as_str)
        .collect();
    match words.is_empty() {
        true => "New mix".to_owned(),
        false => capitalised(&words.join(" ")),
    }
}

/// Up to the next instruction: "like Burial, then something faster" stops at the comma.
fn clause(text: &str) -> &str {
    NEXT_INSTRUCTION
        .find(text)
        .map_or(text, |m| &text[..m.start()])
}

fn names(list: &str) -> Vec<String> {
    NAME_SPLIT
        .split(list)
        .map(|n| n.trim().trim_matches(['.', '"', '\'']).to_owned())
        .filter(|n| (2..=40).contains(&n.chars().count()) && n.split(' ').count() <= 5)
        .collect()
}
