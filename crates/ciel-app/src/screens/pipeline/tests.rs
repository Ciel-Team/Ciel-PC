use super::*;

fn heard(about: &str, output: &str) -> Heard {
    Heard {
        stream: facts(about),
        exclusive: exclusive(output),
        speakers: Some("Speakers".into()),
        volume: 100,
        muted: false,
        crossfade: 0,
        automix: None,
        mixing: false,
        karaoke: false,
        effects: Vec::new(),
    }
}

fn value<'a>(stages: &'a [Stage], title: &str, label: &str) -> &'a str {
    let stage = stages.iter().find(|s| s.title == title).unwrap();
    &stage.rows.iter().find(|r| r.0 == label).unwrap().1
}

#[test]
fn a_youtube_stream_is_lossy_and_already_at_our_rate() {
    let about = "opus · 48 kHz · 160 kbps · Stereo · itag 251 · YouTube (visionOS)";
    let (subtitle, stages) = build(&heard(about, "Off: Windows mixes Ciel with other apps"));
    assert_eq!(subtitle, "opus · 48.0 kHz");
    assert_eq!(value(&stages, "Track Info", "Source"), "YouTube (visionOS)");
    assert_eq!(value(&stages, "Track Info", "Format"), "opus (itag 251)");
    assert_eq!(value(&stages, "Track Info", "Bit depth"), "—");
    assert_eq!(value(&stages, "Decoder", "Decoder"), "ropus (Opus)");
    assert_eq!(value(&stages, "Resampler", "Type"), "None (Passthrough)");
    assert_eq!(
        value(&stages, "DSP & Mixer", "Bit-exact"),
        "No — lossy compressed source"
    );
    assert_eq!(value(&stages, "Output Device", "Device"), "Speakers");
}

#[test]
fn a_lossless_file_says_what_stands_between_it_and_the_speakers() {
    let about = "FLAC · 44.1 kHz · 16-bit · Stereo · Local Storage";
    let (subtitle, stages) = build(&heard(about, ""));
    assert_eq!(subtitle, "Lossless · 16-bit · 44.1 kHz");
    assert_eq!(value(&stages, "Track Info", "PCM rate"), "1411 kbps");
    assert_eq!(
        value(&stages, "Resampler", "I / O rate"),
        "44.1 kHz → 48.0 kHz"
    );
    assert!(value(&stages, "DSP & Mixer", "Bit-exact").starts_with("No — resampled"));
    let out = "Active: Dongle · 24-bit / 48 kHz";
    let at_48 = "FLAC · 48 kHz · 24-bit · Stereo · Local Storage";
    let (subtitle, stages) = build(&heard(at_48, out));
    assert_eq!(subtitle, "Hi-Res Lossless · 24-bit · 48.0 kHz");
    assert!(value(&stages, "DSP & Mixer", "Bit-exact").starts_with("Yes — WASAPI Exclusive"));
    assert_eq!(value(&stages, "Output Device", "Device"), "Dongle");
    assert_eq!(
        value(&stages, "Output Device", "Mixer out"),
        "Bypassed (24-bit · 48.0 kHz)"
    );
}

#[test]
fn nothing_playing_is_dashes() {
    assert!(facts("Measuring the stream…").is_none());
    let (subtitle, stages) = build(&heard("", ""));
    assert_eq!(subtitle, "Playback signal path");
    assert_eq!(value(&stages, "Track Info", "Source"), "—");
    assert_eq!(stages.len(), 5);
}

#[test]
fn the_badge_follows_what_is_decoded() {
    use super::quality;
    assert_eq!(
        quality("FLAC · 44.1 kHz · 16-bit · Stereo · Local Storage", false),
        "lossless"
    );
    assert_eq!(
        quality("FLAC · 96 kHz · 24-bit · Stereo · Qobuz", false),
        "hi-res"
    );
    assert_eq!(quality("FLAC · 96 kHz · 24-bit · Stereo · Qobuz", true), "");
    assert_eq!(
        quality(
            "opus · 48 kHz · 160 kbps · Stereo · itag 251 · YouTube",
            false
        ),
        ""
    );
    assert_eq!(
        quality("mp3 · 44.1 kHz · 320 kbps · Stereo · Addon", false),
        "high"
    );
    assert_eq!(
        quality("eac3 · 48 kHz · 768 kbps · 6 channels · Addon", false),
        "dolby"
    );
    assert_eq!(quality("Measuring the stream…", false), "");
}
