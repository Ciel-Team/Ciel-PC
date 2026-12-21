//! The Audio Pipeline, as 2.x's dialog (`audioPipeline.ts`) lays it out: five stages from
//! the file to the speakers, with what Ciel's own engine does at each.

use slint::{ComponentHandle, ModelRc, VecModel};

use super::Screen;
use crate::{App, Music, Pipeline, PipelineRow, PipelineStage, Sound};

pub(super) fn join(app: &App, screen: &Screen) {
    let (window, player) = (app.as_weak(), screen.player.clone());
    app.global::<Pipeline>().on_open(move || {
        let app = window.unwrap();
        let now = app.global::<Music>().get_now();
        let sound = app.global::<Sound>();
        let effects = [
            (sound.get_equalizer(), "Equalizer"),
            (sound.get_spatial(), "Spatial"),
            (sound.get_eight_d(), "8D"),
            (sound.get_reverb(), "Reverb"),
        ];
        let heard = Heard {
            stream: facts(&now.stream),
            exclusive: exclusive(&player.output.get()),
            speakers: ciel_audio::default_speakers(),
            volume: (now.volume * 100.0).round() as u32,
            muted: now.muted,
            crossfade: now.crossfade,
            automix: now.automix.then_some(now.automix_bars),
            mixing: now.mixing,
            karaoke: now.karaoke,
            effects: effects
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, name)| *name)
                .collect(),
        };
        let (subtitle, stages) = build(&heard);
        let pipeline = app.global::<Pipeline>();
        pipeline.set_subtitle(subtitle.into());
        let stages = stages.into_iter().map(|stage| PipelineStage {
            kind: stage.kind.into(),
            title: stage.title.to_uppercase().into(),
            rows: ModelRc::new(VecModel::from(
                stage
                    .rows
                    .into_iter()
                    .map(|(label, value, accent)| PipelineRow {
                        label: label.into(),
                        value: value.into(),
                        accent: accent.into(),
                    })
                    .collect::<Vec<_>>(),
            )),
        });
        pipeline.set_stages(ModelRc::new(VecModel::from(stages.collect::<Vec<_>>())));
    });
}

mod facts;

use self::facts::{Exclusive, Stream, exclusive, facts};

struct Heard {
    stream: Option<Stream>,
    exclusive: Option<Exclusive>,
    speakers: Option<String>,
    volume: u32,
    muted: bool,
    crossfade: i32,
    automix: Option<i32>,
    mixing: bool,
    karaoke: bool,
    effects: Vec<&'static str>,
}

struct Stage {
    kind: &'static str,
    title: &'static str,
    rows: Vec<(&'static str, String, &'static str)>,
}

const MIX_KHZ: f64 = ciel_audio::RATE as f64 / 1000.0;

fn rate(khz: f64) -> String {
    format!("{khz:.1} kHz")
}

/// The badge beside the song, as 2.x's `qualityOf`: dolby, hi-res, lossless, high, or none
/// while two songs are mixed.
pub(super) fn quality(about: &str, mixing: bool) -> &'static str {
    let Some(stream) = facts(about).filter(|_| !mixing) else {
        return "";
    };
    let codec = stream.codec.to_lowercase();
    if codec.contains("ac-4")
        || codec.contains("ec-3")
        || codec.contains("eac3")
        || codec.contains("dolby")
    {
        "dolby"
    } else if is_lossless(&stream) {
        // Past CD quality, the line Tidal, Qobuz and Apple Music draw.
        match stream.bits.unwrap_or(0) > 16 || stream.khz.unwrap_or(0.0) > 48.0 {
            true => "hi-res",
            false => "lossless",
        }
    } else if stream.kbps.unwrap_or(0) >= 256 {
        "high"
    } else {
        ""
    }
}

fn is_lossless(stream: &Stream) -> bool {
    let codec = stream.codec.to_uppercase();
    stream.bits.is_some()
        || ["FLAC", "ALAC", "WAV", "AIFF", "PCM"]
            .iter()
            .any(|c| codec.starts_with(c))
}

/// The heading's line: the quality, then the depth and rate, as today's qualitySubtitle.
fn subtitle(stream: Option<&Stream>) -> String {
    let Some(stream) = stream else {
        return "Playback signal path".into();
    };
    let tier = if is_lossless(stream) {
        let hi = stream.bits.unwrap_or(0) > 16 || stream.khz.unwrap_or(0.0) > MIX_KHZ;
        if hi { "Hi-Res Lossless" } else { "Lossless" }.to_owned()
    } else if stream.kbps.unwrap_or(0) >= 256 {
        "High quality".to_owned()
    } else if stream.codec.is_empty() {
        "Audio".to_owned()
    } else {
        stream.codec.clone()
    };
    let depth = match stream.bits {
        Some(bits) => Some(format!("{bits}-bit")),
        None => (!stream.codec.is_empty() && tier != stream.codec).then(|| stream.codec.clone()),
    };
    [Some(tier), depth, stream.khz.map(rate)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Whether the speakers get the file's own samples, and if not, the first reason why.
fn bit_exact(heard: &Heard, stream: &Stream) -> (String, &'static str) {
    let no = |why: String| (format!("No — {why}"), "muted");
    if !is_lossless(stream) {
        return no("lossy compressed source".into());
    }
    if heard.muted {
        return no("output muted".into());
    }
    if heard.volume < 100 {
        return no(format!("digital volume ({}%)", heard.volume));
    }
    if heard.mixing {
        return no("active mix gain".into());
    }
    if heard.karaoke {
        return no("karaoke takes the voice out".into());
    }
    if !heard.effects.is_empty() && heard.exclusive.is_none() {
        return no(format!("Audio Lab ({})", heard.effects.join(", ")));
    }
    if let Some(khz) = stream.khz.filter(|khz| (khz - MIX_KHZ).abs() > 0.01) {
        return no(format!("resampled ({} → {})", rate(khz), rate(MIX_KHZ)));
    }
    match &heard.exclusive {
        Some(out) => (
            // Ciel's limiter bends only what is over 90% of full scale.
            format!(
                "Yes — WASAPI Exclusive ({}-bit · {}), peaks over 90% rounded",
                out.bits,
                rate(out.khz)
            ),
            "good",
        ),
        None => no("shared Windows mixer".into()),
    }
}

fn build(heard: &Heard) -> (String, Vec<Stage>) {
    let dash = || "—".to_owned();
    let stream = heard.stream.as_ref();
    let lossless = stream.is_some_and(is_lossless);
    let khz = stream.and_then(|s| s.khz);
    let codec = stream.map(|s| s.codec.clone()).filter(|c| !c.is_empty());
    let channels = |count: u32| match count {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        more => format!("{more} (Surround)"),
    };
    let format = match (&codec, stream.and_then(|s| s.itag.as_ref())) {
        (Some(codec), Some(itag)) => format!("{codec} (itag {itag})"),
        (Some(codec), None) => codec.clone(),
        _ => dash(),
    };
    let pcm = stream.and_then(|s| Some(s.khz? * f64::from(s.bits?) * f64::from(s.channels?)));
    let track = vec![
        ("Source", stream.map_or_else(dash, |s| s.source.clone())),
        ("Format", format),
        (
            "Bit depth",
            stream
                .and_then(|s| s.bits)
                .filter(|_| lossless)
                .map_or_else(dash, |b| format!("{b}-bit")),
        ),
        ("Sample rate", khz.map_or_else(dash, rate)),
        (
            "Bitrate",
            stream
                .and_then(|s| s.kbps)
                .map_or_else(dash, |k| format!("{k} kbps")),
        ),
        (
            "PCM rate",
            pcm.map_or_else(dash, |k| format!("{} kbps", k.round())),
        ),
        (
            "Channels",
            stream.and_then(|s| s.channels).map_or_else(dash, channels),
        ),
    ];
    let decoder = match codec.as_deref() {
        None if stream.is_none() => dash(),
        Some("opus") => "ropus (Opus)".to_owned(),
        Some(codec) => format!("Symphonia ({codec})"),
        None => "Symphonia".to_owned(),
    };
    let passthrough = khz.is_some_and(|khz| (khz - MIX_KHZ).abs() < 0.01);
    let resampler = match (stream, khz) {
        (None, _) => vec![
            ("I / O rate", dash()),
            ("Type", dash()),
            ("Quality", dash()),
        ],
        (Some(_), khz) => vec![
            (
                "I / O rate",
                format!("{} → {}", khz.map_or("Source".into(), rate), rate(MIX_KHZ)),
            ),
            (
                "Type",
                if passthrough {
                    "None (Passthrough)"
                } else {
                    "Windowed sinc (Ciel)"
                }
                .into(),
            ),
            (
                "Quality",
                if passthrough {
                    "Passthrough"
                } else {
                    "Resampled"
                }
                .into(),
            ),
        ],
    };
    let mut blend = match (heard.mixing, heard.automix, heard.crossfade) {
        (true, ..) => "AutoMix Loop Mix".to_owned(),
        (false, Some(bars), _) => format!("AutoMix ({bars} bars)"),
        (false, None, seconds) if seconds > 0 => format!("Crossfade ({seconds}s)"),
        _ => "Bypassed".to_owned(),
    };
    if !heard.effects.is_empty() && heard.exclusive.is_none() {
        blend = format!("{blend} · {}", heard.effects.join(", "));
    }
    let gain = match heard.muted {
        true => "Muted (0%)".to_owned(),
        false => format!("{}%", heard.volume),
    };
    let ex = heard.exclusive.as_ref();
    let (verdict, verdict_accent) = stream.map_or((dash(), "muted"), |s| bit_exact(heard, s));
    let dsp = vec![
        (
            "Format",
            if stream.is_some() {
                "Float32 PCM".into()
            } else {
                dash()
            },
        ),
        ("Sample rate", rate(MIX_KHZ)),
        ("Loudness", "Flat".into()),
        ("Blend / FX", blend),
        ("Output gain", gain),
        (
            "Output API",
            if ex.is_some() {
                "WASAPI Exclusive"
            } else {
                "WASAPI Shared"
            }
            .into(),
        ),
        ("Bit-exact", verdict),
    ];
    let device = ex
        .map(|out| out.device.clone())
        .or_else(|| heard.speakers.clone())
        .unwrap_or_else(|| "System Default".into());
    let output = vec![
        ("Device", device, ""),
        (
            "Transport",
            match ex {
                Some(_) => "Windows WASAPI Exclusive · Direct Hardware".into(),
                None => "Ciel · Windows".into(),
            },
            "",
        ),
        (
            "Mixer out",
            match ex {
                Some(out) => format!("Bypassed ({}-bit · {})", out.bits, rate(out.khz)),
                None => format!("{} · Stereo", rate(MIX_KHZ)),
            },
            if ex.is_some() { "good" } else { "" },
        ),
    ];
    let plain =
        |rows: Vec<(&'static str, String)>| rows.into_iter().map(|(l, v)| (l, v, "")).collect();
    let mut resampler: Vec<_> = plain(resampler);
    if passthrough && let Some(quality) = resampler.last_mut() {
        quality.2 = "good";
    }
    let mut dsp: Vec<_> = plain(dsp);
    if let Some(last) = dsp.last_mut() {
        last.2 = verdict_accent;
    }
    let stages = vec![
        Stage {
            kind: "track",
            title: "Track Info",
            rows: plain(track),
        },
        Stage {
            kind: "decoder",
            title: "Decoder",
            rows: plain(vec![
                ("Decoder", decoder),
                (
                    "Output",
                    if stream.is_some() {
                        "Float32 PCM".into()
                    } else {
                        dash()
                    },
                ),
            ]),
        },
        Stage {
            kind: "resampler",
            title: "Resampler",
            rows: resampler,
        },
        Stage {
            kind: "dsp",
            title: "DSP & Mixer",
            rows: dsp,
        },
        Stage {
            kind: "output",
            title: "Output Device",
            rows: output,
        },
    ];
    (subtitle(stream), stages)
}

#[cfg(test)]
mod tests;
