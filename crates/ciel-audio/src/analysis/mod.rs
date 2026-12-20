//! What AutoMix knows about a song: Ciel Android's analyser (key, energy, phrases, a
//! backup beat) and the two models both apps share (Beat This! for beats, open-unmix
//! for the voice).
//!
//! The files here, apart from this one, come from AGPL-3.0 projects and keep that
//! licence (`LICENSE-AGPL`); Ciel is GPL-3.0, which section 13 lets them join.

mod models;
pub mod resample;
mod song;
pub(crate) mod spectra;
mod stems;
mod tempo;

pub use models::{
    BEAT_FPS, Beats, MODEL_FILES, Model, ModelFile, VOCAL_FPS, VOCAL_FRAMES, VOCAL_WINDOW_SEC,
    VocalCurve, beat_logits, beats, find_models_with, rest, vocal_curve, vocal_mask,
};
pub use song::{Cue, Phrase, Point, Song, analyse};
pub use stems::stem_vocal_mask;
pub use tempo::{Tempo, tempo};
