use super::*;

fn heard(about: &str, output: &str) -> Heard {
    Heard {
        stream: facts(about),
        exclusive: exclusive(output),
        speakers: Some("Speakers".into()),
        volume: 100,
        ..Heard::default()
    }
}

fn value<'a>(stages: &'a [Stage], title: &str, label: &str) -> &'a str {
    let stage = stages.iter().find(|s| s.title == title).unwrap();
    &stage.rows.iter().find(|r| r.label == label).unwrap().value
}

fn read(about: &str, output: &str) -> (String, Vec<Stage>) {
    let heard = heard(about, output);
    (subtitle(heard.stream.as_ref(), false), stages(&heard))
}

#[test]
fn a_youtube_stream_is_lossy_and_already_at_our_rate() {
    let about = "opus · 48 kHz · 160 kbps · Stereo · itag 251 · YouTube (visionOS)";
    let (subtitle, stages) = read(about, "Off: Windows mixes Ciel with other apps");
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
    let (subtitle, stages) = read(about, "");
    assert_eq!(subtitle, "Lossless · 16-bit · 44.1 kHz");
    assert_eq!(value(&stages, "Track Info", "PCM rate"), "1411 kbps");
    assert_eq!(
        value(&stages, "Resampler", "I / O rate"),
        "44.1 kHz → 48.0 kHz"
    );
    assert!(value(&stages, "DSP & Mixer", "Bit-exact").starts_with("No — resampled"));
    let out = "Active: Dongle · 24-bit / 48 kHz";
    let at_48 = "FLAC · 48 kHz · 24-bit · Stereo · Local Storage";
    let (subtitle, stages) = read(at_48, out);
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
    let (subtitle, stages) = read("", "");
    assert_eq!(subtitle, "Playback signal path");
    assert_eq!(value(&stages, "Track Info", "Source"), "—");
    assert_eq!(stages.len(), 5);
}

#[test]
fn the_badge_follows_what_is_decoded() {
    let called = |about| facts(about).and_then(|stream| quality(&stream));
    let flac = "FLAC · 44.1 kHz · 16-bit · Stereo · Local Storage";
    assert_eq!(called(flac), Some(Quality::Lossless));
    let past = "FLAC · 96 kHz · 24-bit · Stereo · Qobuz";
    assert_eq!(called(past), Some(Quality::HiRes));
    let opus = "opus · 48 kHz · 160 kbps · Stereo · itag 251 · YouTube";
    assert_eq!(called(opus), None);
    let mp3 = "mp3 · 44.1 kHz · 320 kbps · Stereo · Addon";
    assert_eq!(called(mp3), Some(Quality::High));
    let atmos = "eac3 · 48 kHz · 768 kbps · 6 channels · Addon";
    assert_eq!(called(atmos), Some(Quality::Dolby));
}
