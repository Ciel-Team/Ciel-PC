//! What the feed's countries change about the moods, as today's livePicks.ts: the season,
//! and which of a mood's shelves is the country's own.

use super::When;

const SOUTHERN: &[&str] = &[
    "AU", "NZ", "ZA", "AR", "CL", "UY", "PY", "BO", "PE", "BR", "NA", "BW", "ZW", "ZM", "MZ", "MG",
];
const NORTHERN: &[&str] = &[
    "US", "CA", "GB", "IE", "FR", "DE", "ES", "IT", "NL", "SE", "NO", "FI", "DK", "JP", "KR", "CN",
    "IN", "PK", "BD", "MX",
];

/// Whether it is summer in `countries` (the feed's, else this computer's), when they all
/// share a half of the world, as today's isSummer.
pub fn is_summer(now: When, countries: &[String]) -> bool {
    let all = |side: &[&str]| {
        !countries.is_empty() && countries.iter().all(|c| side.contains(&c.as_str()))
    };
    (all(SOUTHERN) && matches!(now.month, 12 | 1 | 2))
        || (all(NORTHERN) && (6..=8).contains(&now.month))
}

/// Words in a shelf's title that make it the country's own, as today's moodRegionHints.
pub(super) fn regional_words(country: &str) -> &'static [&'static str] {
    match country {
        "IN" => &["bollywood", "indian", "hindi", "punjabi", "desi"],
        "PK" => &["pakistani", "urdu", "punjabi"],
        "KR" => &["k-pop", "korean"],
        "JP" => &["j-pop", "japanese"],
        "BR" => &["brazil", "sertanejo", "funk"],
        "MX" | "ES" | "AR" | "CO" | "CL" | "PE" => &["latin", "latino", "reggaeton"],
        _ => &[],
    }
}
