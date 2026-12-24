use super::*;
use crate::analysis::{ENGINE, ENGINE_FOLDER};

#[test]
fn peaks_merge_and_land_between_frames() {
    let logits = [
        -1.0, 0.5, 2.0, 2.0, 0.5, -1.0, -1.0, -1.0, -1.0, -1.0, 3.0, 1.0, -1.0,
    ];
    let peaks = pick_peaks(&logits);
    assert_eq!(peaks.len(), 2, "{peaks:?}");
    assert!(
        (peaks[1] - 9.875).abs() < 1e-9 || peaks[1] > 9.5,
        "{peaks:?}"
    );
}

#[test]
fn a_steady_grid_is_trusted() {
    let beats: Vec<f64> = (0..32).map(|i| f64::from(i) * 0.5).collect();
    assert!((tempo_from_beats(&beats) - 120.0).abs() < 1e-9);
    assert!((grid_confidence(&beats, &[3.0; 32]) - 0.95).abs() < 1e-9);
}

/// The models in this repository, the same files every release carries.
fn here(file: &ModelFile) -> Result<PathBuf> {
    // The engine isn't kept in the repository: `cargo xtask check` fetches it.
    let folder = if ENGINE.iter().any(|engine| engine.name == file.name) {
        format!("../../target/{ENGINE_FOLDER}")
    } else {
        "models".to_owned()
    };
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(folder)
        .join(file.name))
}

/// A changed model needs its new sum here, and in every release from then on.
#[test]
fn the_pinned_sums_are_the_files_in_the_repository() {
    use sha2::{Digest, Sha256};
    for &file in MODEL_FILES.iter().chain(ENGINE) {
        let bytes = std::fs::read(here(file).unwrap()).unwrap();
        let sum: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            (sum.as_str(), bytes.len() as u64),
            (file.sha256, file.size),
            "{}",
            file.name
        );
    }
}

/// Runs the real models, so a few seconds.
#[test]
fn both_models_answer() {
    find_models_with(here);
    let rate = BEAT_RATE as usize;
    let clicks: Vec<f32> = (0..rate * 20)
        .map(|i| {
            if i % (rate / 2) < 200 {
                ((i % 200) as f32 * 0.4).sin()
            } else {
                0.0
            }
        })
        .collect();
    let found = beats(&clicks, 0.0).expect("beats");
    assert!((found.bpm - 120.0).abs() < 3.0, "{found:?}");
    let tone: Vec<f32> = (0..44100 * 5)
        .map(|i| (i as f32 * 0.06).sin() * 0.3)
        .collect();
    let curve = vocal_curve(&tone, &tone).expect("voice");
    assert_eq!(curve.len(), 44100 * 5 / VOCAL_HOP + 1);
    assert!(curve.iter().all(|v| (0.0..=1.0).contains(v)));
}
