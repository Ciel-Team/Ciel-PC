//! The text model (all-MiniLM-L6-v2) turns a sentence into 384 numbers that capture its
//! meaning, so Studio can see which searches are closest to the description. Words are
//! split the BERT way: lower case, no accents, punctuation separated, then the longest
//! known pieces.

use std::{
    collections::HashMap,
    fs,
    sync::{OnceLock, atomic::AtomicBool},
};

use anyhow::{Context, Result};
use ciel_audio::ort::{self, value::Tensor};
use ciel_core::matching::fold;

use crate::models::{self, TEXT, WORDS};

const WIDTH: usize = 384;
const LONGEST: usize = 128;

struct Vocabulary {
    ids: HashMap<String, i64>,
    unknown: i64,
    start: i64,
    end: i64,
}

fn vocabulary() -> Result<&'static Vocabulary> {
    static VOCABULARY: OnceLock<Vocabulary> = OnceLock::new();
    if let Some(known) = VOCABULARY.get() {
        return Ok(known);
    }
    let folder = models::installed_folder().context("the text model isn't installed")?;
    let text = fs::read_to_string(folder.join(WORDS.name))?;
    let ids: HashMap<String, i64> = text
        .lines()
        .enumerate()
        .map(|(i, w)| (w.to_owned(), i as i64))
        .collect();
    let id = |w: &str| ids.get(w).copied().context("the word list is incomplete");
    let made = Vocabulary {
        unknown: id("[UNK]")?,
        start: id("[CLS]")?,
        end: id("[SEP]")?,
        ids,
    };
    Ok(VOCABULARY.get_or_init(|| made))
}

/// BERT's pieces: words and punctuation apart, each word as the longest pieces known.
fn tokens(vocabulary: &Vocabulary, text: &str) -> Vec<i64> {
    let text = fold(&text.to_lowercase());
    let mut words: Vec<String> = Vec::new();
    for part in text.split_whitespace() {
        let mut word = String::new();
        for c in part.chars() {
            if c.is_ascii_punctuation() || (!c.is_alphanumeric() && !c.is_whitespace()) {
                words.extend((!word.is_empty()).then(|| std::mem::take(&mut word)));
                words.push(c.to_string());
            } else {
                word.push(c);
            }
        }
        words.extend((!word.is_empty()).then_some(word));
    }
    let mut out = vec![vocabulary.start];
    for word in words {
        let chars: Vec<char> = word.chars().collect();
        let (mut from, mut pieces) = (0, Vec::new());
        while from < chars.len() {
            let found = (from + 1..=chars.len()).rev().find_map(|to| {
                let piece: String = chars[from..to].iter().collect();
                let piece = if from > 0 {
                    format!("##{piece}")
                } else {
                    piece
                };
                vocabulary.ids.get(&piece).map(|&id| (to, id))
            });
            let Some((to, id)) = found else {
                pieces = vec![vocabulary.unknown];
                break;
            };
            pieces.push(id);
            from = to;
        }
        out.extend(pieces);
    }
    out.truncate(LONGEST - 1);
    out.push(vocabulary.end);
    out
}

/// A sentence's meaning as a unit vector.
fn embed(text: &str) -> Result<Vec<f32>> {
    let ids = tokens(vocabulary()?, text);
    let count = ids.len();
    TEXT.with(|session| {
        let shape = vec![1, count];
        let outputs = session.run(ort::inputs![
            "input_ids" => Tensor::from_array((shape.clone(), ids))?,
            "attention_mask" => Tensor::from_array((shape.clone(), vec![1i64; count]))?,
            "token_type_ids" => Tensor::from_array((shape, vec![0i64; count]))?,
        ])?;
        let (_, hidden) = outputs[0].try_extract_tensor::<f32>()?;
        anyhow::ensure!(
            hidden.len() == count * WIDTH,
            "the text model answered oddly"
        );
        let mut mean = vec![0f32; WIDTH];
        for token in hidden.chunks(WIDTH) {
            mean.iter_mut()
                .zip(token)
                .for_each(|(m, v)| *m += v / count as f32);
        }
        let length = mean.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        Ok(mean.into_iter().map(|v| v / length).collect())
    })
}

/// Gets the model once. Without it Studio still ranks, only less closely.
pub fn fetch() {
    let Some(folder) = models::installed_folder() else {
        return;
    };
    for file in [&TEXT.file, &WORDS] {
        if !models::is_present(folder, file)
            && let Err(problem) = models::fetch(folder, file, &AtomicBool::new(false), |_| {})
        {
            eprintln!("studio: text model: {problem:#}");
            return;
        }
    }
}

/// How close in meaning each text is to the prompt, 0 to 1; None without the model.
pub fn closeness(prompt: &str, texts: &[String]) -> Option<Vec<f32>> {
    if !models::installed(&[&TEXT.file, &WORDS]) {
        return None;
    }
    let scored = (|| -> Result<Vec<f32>> {
        let wanted = embed(prompt)?;
        texts
            .iter()
            .map(|text| {
                Ok(embed(text)?
                    .iter()
                    .zip(&wanted)
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    .max(0.0))
            })
            .collect()
    })();
    scored
        .inspect_err(|problem| eprintln!("studio: text model: {problem:#}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the text model in the development profile"]
    fn a_rainy_drive_is_closer_to_rainy_songs_than_to_workouts() {
        let profile = std::path::PathBuf::from(std::env::var("APPDATA").unwrap())
            .join("app.ciel.haze.preview.project");
        models::find_in(&profile);
        let vocabulary = vocabulary().unwrap();
        assert_eq!(
            tokens(vocabulary, "Hello, world!").len(),
            6,
            "[CLS] hello , world ! [SEP]"
        );
        let texts = ["rainy night r&b".to_owned(), "gym workout hype".to_owned()];
        let scores = closeness("a mellow playlist for a rainy late-night drive", &texts).unwrap();
        println!("{scores:?}");
        assert!(scores[0] > scores[1] + 0.1, "{scores:?}");
    }
}
