//! Builds Ciel Android's analyser from a checkout of diimhaze/ciel, found at
//! `CIEL_ANDROID` or beside this project.

use std::{env, path::PathBuf};

fn main() {
    let root = env::var("CIEL_ANDROID").map_or_else(
        |_| PathBuf::from("../../../ciel-android-ref"),
        PathBuf::from,
    );
    let analyzer = root.join("shared/native/analyzer");
    assert!(
        analyzer.exists(),
        "no Ciel Android checkout at {}: set CIEL_ANDROID",
        root.display()
    );
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .include(&analyzer)
        .files(
            ["audio_analysis.cpp", "tempo_analysis.cpp", "resampler.cpp"].map(|f| analyzer.join(f)),
        )
        .file("shim.cpp")
        .opt_level(2)
        .compile("android_analyzer");
    println!("cargo:rerun-if-changed=shim.cpp");
    println!("cargo:rerun-if-env-changed=CIEL_ANDROID");
}
