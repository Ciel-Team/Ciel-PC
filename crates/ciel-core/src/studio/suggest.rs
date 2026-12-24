//! Names and sentences for a playlist or a Studio prompt, read from what is typed, the
//! songs in it and their genres. Word lists only, so it answers as you type. Matches the
//! phone app.

use super::lexicon::{GENRES, MOODS, energy_of, genres_in, moods_in};

/// A song as this reads it: its title and its artists.
pub type Heard<'a> = (&'a str, &'a str);

/// Fewer letters than this finish too many everyday words into moods.
const SHORTEST: usize = 3;

/// Up to three names; the ones that carry on from `typed` when any do.
pub fn names(typed: &str, songs: &[Heard], genres: &[String]) -> Vec<String> {
    let finished = finished(typed);
    let text = finished.as_deref().unwrap_or(typed);
    let (mood, genre) = flavour(text, songs, genres);
    let mut all = Vec::new();
    if let (Some(mood), Some(genre)) = (&mood, &genre) {
        all.push(format!("{mood} {genre}"));
    }
    if let Some(mood) = &mood {
        if mood.contains(' ') {
            all.push(mood.clone());
        }
        all.push(format!("{mood} mix"));
        all.push(format!("{mood} hours"));
    }
    if let Some(genre) = &genre {
        all.push(format!("{genre} essentials"));
        all.push(format!("{genre} mix"));
    }
    if let Some(artist) = artists(songs).first() {
        all.push(format!("{artist} and more"));
    }
    let start = typed.trim().to_lowercase();
    let carries_on = |name: &String| name.to_lowercase().starts_with(&start);
    let mut picked: Vec<String> = finished.iter().map(|t| capital(t.trim())).collect();
    if picked.is_empty() && !all.iter().any(carries_on) {
        picked = all;
    } else {
        picked.extend(all.into_iter().filter(carries_on));
    }
    tidy(picked, typed, 3)
}

/// Up to three ways to carry on the sentence, each starting with what is typed.
pub fn sentences(typed: &str, songs: &[Heard], genres: &[String]) -> Vec<String> {
    let finished = finished(typed);
    let base = finished.as_deref().unwrap_or(typed).trim();
    let (mood, genre) = flavour(base, songs, genres);
    let who = listed(&artists(songs));
    let time = mood.as_deref().map(occasion);
    let mut out = Vec::new();
    if base.is_empty() {
        let kind = match (&mood, &genre) {
            (Some(mood), Some(genre)) => format!("{mood} {genre}"),
            (Some(mood), None) => format!("{mood} songs"),
            (None, Some(genre)) => genre.clone(),
            (None, None) => "Songs".to_owned(),
        };
        out.extend(who.map(|who| format!("{kind} with {who}.")));
        out.extend(time.map(|time| format!("{kind} for {time}.")));
        return tidy(out, typed, 3);
    }
    let lower = base.to_lowercase();
    match lower.split_whitespace().next_back().unwrap_or_default() {
        "with" | "by" | "from" | "like" => out.extend(who.map(|who| format!("{base} {who}."))),
        "for" => out.push(format!("{base} {}.", time.unwrap_or("any time"))),
        _ => {
            out.extend(finished.iter().map(|t| t.trim().to_owned()));
            let stem = base.trim_end_matches(['.', ',']);
            let named = artists(songs)
                .first()
                .is_some_and(|a| lower.contains(&a.to_lowercase()));
            out.extend(
                who.filter(|_| !named)
                    .map(|who| format!("{stem} with {who}.")),
            );
            // "Rainy night for rainy days" says it twice, so not after a mood.
            let said = lower.contains(" for ") || MOODS.iter().any(|(m, _)| lower.ends_with(m));
            out.extend(
                time.filter(|_| !said)
                    .map(|time| format!("{stem} for {time}.")),
            );
        }
    }
    tidy(out, typed, 3)
}

/// `typed` with its last words finished into a mood or genre, when they begin one.
fn finished(typed: &str) -> Option<String> {
    // ASCII lowercase keeps every byte where it was.
    let lower = typed.to_ascii_lowercase();
    let mut starts: Vec<usize> = lower
        .char_indices()
        .filter(|&(at, c)| c != ' ' && (at == 0 || lower[..at].ends_with(' ')))
        .map(|(at, _)| at)
        .collect();
    // Longest tail first, so "late ni" is read before "ni".
    starts.drain(..starts.len().saturating_sub(3));
    let words = || MOODS.iter().map(|(m, _)| *m).chain(GENRES.iter().copied());
    for tail in starts.into_iter().map(|at| &lower[at..]) {
        if tail.ends_with(' ') || tail.len() < SHORTEST {
            continue;
        }
        if words().any(|word| word == tail) {
            return None;
        }
        if let Some(word) = words().find(|word| word.starts_with(tail)) {
            return Some(format!("{typed}{}", &word[tail.len()..]));
        }
    }
    None
}

/// The mood and genre: what is typed first, else what the songs show.
fn flavour(text: &str, songs: &[Heard], genres: &[String]) -> (Option<String>, Option<String>) {
    let mood = moods_in(text).into_iter().next().or_else(|| {
        let titles = songs.iter().flat_map(|(title, _)| moods_in(title));
        // One title saying "hard" doesn't make the list hard.
        ranked(titles)
            .into_iter()
            .find(|(_, n)| *n > 1)
            .map(|(m, _)| m)
    });
    let genre = genres_in(text).into_iter().next();
    let genre = genre
        .map(|g| spelled(&g))
        .or_else(|| genres.first().cloned());
    (
        mood.map(|m| spelled(if m == "rain" { "rainy" } else { &m })),
        genre,
    )
}

/// Each artist once, the one with the most songs first.
pub fn artists(songs: &[Heard]) -> Vec<String> {
    let first = songs.iter().filter_map(|(_, by)| {
        let name = by.split(',').next().unwrap_or_default().trim();
        (!name.is_empty() && !name.eq_ignore_ascii_case("unknown artist")).then(|| name.to_owned())
    });
    ranked(first).into_iter().map(|(name, _)| name).collect()
}

/// Counted, most frequent first, ties in the order met.
fn ranked(words: impl Iterator<Item = String>) -> Vec<(String, usize)> {
    let mut counted: Vec<(String, usize)> = Vec::new();
    for word in words {
        match counted.iter_mut().find(|(known, _)| *known == word) {
            Some((_, n)) => *n += 1,
            None => counted.push((word, 1)),
        }
    }
    counted.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counted
}

fn listed(artists: &[String]) -> Option<String> {
    Some(match artists {
        [] => return None,
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, ..] => format!("{one}, {two} and more"),
    })
}

/// When a mood's music is for.
fn occasion(mood: &str) -> &'static str {
    let mood = mood.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| mood.contains(w));
    match () {
        () if has(&["late"]) => "late nights",
        () if has(&["road trip"]) => "the road",
        () if has(&["driv"]) => "the drive",
        () if has(&["rain"]) => "rainy days",
        () if has(&["night"]) => "the night",
        () if has(&["morning", "sunrise"]) => "slow mornings",
        () if has(&["sunset"]) => "the sunset",
        () if has(&["summer"]) => "summer days",
        () if has(&["winter"]) => "winter evenings",
        () if has(&["autumn"]) => "autumn walks",
        () if has(&["study", "focus"]) => "getting work done",
        () if has(&["sleep"]) => "falling asleep",
        () if has(&["workout", "gym", "running"]) => "the workout",
        () if has(&["party", "club", "danc"]) => "the party",
        () => match energy_of(&mood) {
            Some(energy) if energy < 0.4 => "winding down",
            Some(energy) if energy >= 0.7 => "turning it up",
            _ => "any time",
        },
    }
}

/// A word from the lists as a sentence writes it.
fn spelled(word: &str) -> String {
    let word = match word {
        "edm" | "idm" => word.to_uppercase(),
        "dnb" => "DnB".to_owned(),
        _ => word
            .replace("r&b", "R&B")
            .replace("rnb", "R&B")
            .replace("uk ", "UK "),
    };
    capital(&word)
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// No repeats, nothing that only says what is already typed, and no more than `most`.
fn tidy(all: Vec<String>, typed: &str, most: usize) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for one in all {
        let same = |other: &str| other.trim().eq_ignore_ascii_case(&one);
        if kept.len() < most && !same(typed) && !kept.iter().any(|k| same(k)) {
            kept.push(one);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_finished_and_the_songs_fill_in_the_rest() {
        let songs = [
            ("Midnight Rain", "SZA"),
            ("Rain on Me", "SZA, Kendrick Lamar"),
            ("Ivy", "Frank Ocean"),
        ];
        let genres = ["R&B".to_owned()];
        assert_eq!(names("Late ni", &[], &[])[0], "Late night drive");
        assert_eq!(names("", &songs, &genres)[0], "Rainy R&B");
        assert_eq!(
            sentences("", &songs, &genres)[0],
            "Rainy R&B with SZA and Frank Ocean."
        );
        assert_eq!(
            sentences("Songs by", &songs, &genres),
            ["Songs by SZA and Frank Ocean."]
        );
        assert_eq!(
            sentences("40 songs for a rai", &[], &[]),
            ["40 songs for a rainy"]
        );
        // Whole words and short ones stay as typed.
        assert_eq!(finished("so chill"), None);
        assert_eq!(finished("made in"), None);
    }
}
