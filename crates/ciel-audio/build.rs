//! Builds Signalsmith Stretch (third_party/signalsmith), AutoMix's time-stretcher.

fn main() {
    let folder = std::path::Path::new("third_party/signalsmith");
    println!("cargo::rerun-if-changed={}", folder.display());
    cc::Build::new()
        .cpp(true)
        .std("c++14")
        .include(folder)
        .file(folder.join("wrapper.cpp"))
        // Audio runs on it in real time, even in a debug build.
        .opt_level(2)
        .warnings(false)
        .compile("signalsmith-stretch");
}
