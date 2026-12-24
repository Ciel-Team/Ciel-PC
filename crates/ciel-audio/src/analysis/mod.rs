//! What AutoMix needs to know about a song: Ciel Android's analyser (key, energy, phrases
//! and a backup beat finder) and two models (Beat This! for beats, open-unmix for voice).
//!
//! The other files here come from AGPL-3.0 projects and keep that licence
//! (`LICENSE-AGPL`). Ciel is GPL-3.0, and section 13 of both licences allows combining
//! them.

mod engine;
mod models;
pub mod resample;
mod song;
pub(crate) mod spectra;
mod stems;
mod tempo;

pub use engine::{ENGINE, ENGINE_FOLDER};
pub use models::{
    BEAT_FPS, Beats, MODEL_FILES, Model, ModelFile, VOCAL_FPS, VOCAL_FRAMES, VOCAL_WINDOW_SEC,
    VocalCurve, beat_logits, beats, find_models_with, rest, vocal_curve, vocal_mask,
};
pub use song::{Cue, Phrase, Point, Song, analyse};
pub use stems::stem_vocal_mask;
pub use tempo::{Tempo, tempo};
