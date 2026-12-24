//! What the Audio Pipeline shows: five stages from the file to the speakers, and what
//! Ciel does at each.

use crate::i18n::{fill, tr};

/// What Stats for Nerds says of the stream: "opus · 48 kHz · 160 kbps · Stereo · itag 251 ·
/// YouTube (visionOS)", or "FLAC · 44.1 kHz · 16-bit · Stereo · Local Storage".
#[derive(Debug, Default, PartialEq)]
pub struct Stream {
    codec: String,
    khz: Option<f64>,
    kbps: Option<u32>,
    bits: Option<u32>,
    channels: Option<u32>,
    itag: Option<String>,
    source: String,
}

pub fn facts(about: &str) -> Option<Stream> {
    // A note such as "Measuring the stream…" is not a stream description yet.
    if !about.contains(" · ") {
        return None;
    }
    let mut stream = Stream::default();
    for (at, part) in about.split(" · ").enumerate() {
        if let Some(khz) = part.strip_suffix(" kHz") {
            stream.khz = khz.parse().ok();
        } else if let Some(kbps) = part.strip_suffix(" kbps") {
            stream.kbps = kbps.parse().ok();
        } else if let Some(bits) = part.strip_suffix("-bit") {
            stream.bits = bits.parse().ok();
        } else if let Some(itag) = part.strip_prefix("itag ") {
            stream.itag = Some(itag.to_owned());
        } else if part == "Mono" || part == "Stereo" || part.ends_with(" channels") {
            stream.channels = match part {
                "Mono" => Some(1),
                "Stereo" => Some(2),
                more => more.split(' ').next().and_then(|n| n.parse().ok()),
            };
        } else if at == 0 {
            stream.codec = part.to_owned();
        } else {
            stream.source = part.to_owned();
        }
    }
    Some(stream)
}

/// The exclusive output, from "Active: Speakers (…) · 24-bit / 48 kHz".
#[derive(Debug, PartialEq)]
pub struct Exclusive {
    device: String,
    bits: u32,
    khz: f64,
}

pub fn exclusive(output: &str) -> Option<Exclusive> {
    let (device, format) = output.strip_prefix("Active: ")?.rsplit_once(" · ")?;
    let (bits, khz) = format.split_once(" / ")?;
    let bits = bits.split(|c: char| !c.is_ascii_digit()).next()?;
    Some(Exclusive {
        device: device.to_owned(),
        bits: bits.parse().ok()?,
        khz: khz.strip_suffix(" kHz")?.parse().ok()?,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quality {
    Dolby,
    HiRes,
    Lossless,
    High,
}

impl Quality {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dolby => tr("Dolby Atmos"),
            Self::HiRes => tr("Hi-Res Lossless"),
            Self::Lossless => tr("Lossless"),
            Self::High => tr("High quality"),
        }
    }
}

/// What the stream is good enough to be called, if anything.
pub fn quality(stream: &Stream) -> Option<Quality> {
    let codec = stream.codec.to_lowercase();
    if ["ac-4", "ec-3", "eac3", "dolby", "atmos"]
        .iter()
        .any(|name| codec.contains(name))
    {
        return Some(Quality::Dolby);
    }
    if is_lossless(stream) {
        // Better than CD quality, the threshold Tidal, Qobuz and Apple Music use.
        let past = stream.bits.unwrap_or(0) > 16 || stream.khz.unwrap_or(0.0) > 48.0;
        return Some(if past {
            Quality::HiRes
        } else {
            Quality::Lossless
        });
    }
    (stream.kbps.unwrap_or(0) >= 256).then_some(Quality::High)
}

fn is_lossless(stream: &Stream) -> bool {
    const LOSSLESS: [&str; 8] = ["FLAC", "ALAC", "WAV", "PCM", "AIFF", "DSD", "MLP", "TRUEHD"];
    let codec = stream.codec.to_uppercase();
    stream.bits.is_some() || LOSSLESS.iter().any(|name| codec.starts_with(name))
}

/// What the engine is doing with the stream.
#[derive(Default)]
pub struct Heard {
    pub stream: Option<Stream>,
    pub exclusive: Option<Exclusive>,
    pub speakers: Option<String>,
    /// Out of 100.
    pub volume: u32,
    pub muted: bool,
    pub crossfade: f64,
    /// How many bars, while AutoMix is on.
    pub automix: Option<f64>,
    pub mixing: bool,
    pub karaoke: bool,
    pub effects: Vec<&'static str>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Accent {
    #[default]
    Plain,
    Good,
    Muted,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
    pub accent: Accent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub icon: &'static str,
    pub title: &'static str,
    pub rows: Vec<Row>,
}

const MIX_KHZ: f64 = ciel_audio::RATE as f64 / 1000.0;
/// The operating system, and the names of its shared and exclusive outputs.
const OS: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "macOS"
} else {
    "Linux"
};
const SHARED: &str = if cfg!(windows) {
    "WASAPI Shared"
} else if cfg!(target_os = "macos") {
    "Core Audio"
} else {
    "ALSA"
};

fn rate(khz: f64) -> String {
    format!("{khz:.1} kHz")
}

fn dash() -> String {
    "—".to_owned()
}

fn row(label: &'static str, value: String) -> Row {
    Row {
        label,
        value,
        accent: Accent::Plain,
    }
}

/// The heading line: quality, then bit depth and sample rate.
pub fn subtitle(stream: Option<&Stream>, upgrading: bool) -> String {
    let Some(stream) = stream else {
        return match upgrading {
            true => tr("Upgrading quality…").into(),
            false => tr("Playback signal path").into(),
        };
    };
    let tier = match quality(stream) {
        None | Some(Quality::High) if upgrading => tr("Upgrading quality").to_owned(),
        Some(quality) => quality.label().to_owned(),
        None if stream.codec.is_empty() => tr("Audio").to_owned(),
        None => stream.codec.clone(),
    };
    let depth = match stream.bits {
        Some(bits) => Some(fill("{bits}-bit", &[("bits", &bits)])),
        None => (!stream.codec.is_empty() && tier != stream.codec).then(|| stream.codec.clone()),
    };
    let parts = [Some(tier), depth, stream.khz.map(rate)];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Whether the speakers get the file's exact samples, and if not, the first reason why.
fn bit_exact(heard: &Heard, stream: &Stream) -> (String, Accent) {
    let no = |why: String| (fill("No — {why}", &[("why", &why)]), Accent::Muted);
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
            // Ciel's limiter only changes what is above 90% of full volume.
            format!(
                "Yes — WASAPI Exclusive ({}-bit · {}), peaks over 90% rounded",
                out.bits,
                rate(out.khz)
            ),
            Accent::Good,
        ),
        None => no("shared OS audio mixer".into()),
    }
}

fn track_rows(stream: Option<&Stream>) -> Vec<Row> {
    let text = |value: Option<String>| value.unwrap_or_else(dash);
    let codec = stream.map(|s| &s.codec).filter(|c| !c.is_empty());
    let format = codec.map(
        |codec| match stream.and_then(|stream| stream.itag.as_ref()) {
            Some(itag) => fill(
                "{codec} (itag {itag})",
                &[("codec", &codec), ("itag", &itag)],
            ),
            None => codec.clone(),
        },
    );
    let bits = stream.filter(|s| is_lossless(s)).and_then(|s| s.bits);
    let pcm = stream.and_then(|s| Some(s.khz? * f64::from(s.bits?) * f64::from(s.channels?)));
    let channels = stream.and_then(|s| s.channels).map(|count| match count {
        1 => tr("Mono").to_owned(),
        2 => tr("Stereo").to_owned(),
        more => fill("{more} (Surround)", &[("more", &more)]),
    });
    vec![
        row("Source", text(stream.map(|s| s.source.clone()))),
        row("Format", text(format)),
        row(
            "Bit depth",
            text(bits.map(|b| fill("{b}-bit", &[("b", &b)]))),
        ),
        row("Sample rate", text(stream.and_then(|s| s.khz).map(rate))),
        row(
            "Bitrate",
            text(
                stream
                    .and_then(|s| s.kbps)
                    .map(|k| fill("{k} kbps", &[("k", &k)])),
            ),
        ),
        row("PCM rate", text(pcm.map(|k| format!("{} kbps", k.round())))),
        row("Channels", text(channels)),
    ]
}

fn resampler_rows(stream: Option<&Stream>) -> Vec<Row> {
    let Some(stream) = stream else {
        return ["I / O rate", "Type", "Quality"]
            .map(|label| row(label, dash()))
            .to_vec();
    };
    let through = stream.khz.is_some_and(|khz| (khz - MIX_KHZ).abs() < 0.01);
    let from = stream.khz.map_or_else(|| tr("Source").to_owned(), rate);
    let (kind, quality) = match through {
        true => ("None (Passthrough)", "Passthrough"),
        false => ("Windowed sinc (Ciel)", "Resampled"),
    };
    let mut last = row("Quality", quality.to_owned());
    if through {
        last.accent = Accent::Good;
    }
    vec![
        row("I / O rate", format!("{from} → {}", rate(MIX_KHZ))),
        row("Type", kind.to_owned()),
        last,
    ]
}

fn mixer_rows(heard: &Heard) -> Vec<Row> {
    let stream = heard.stream.as_ref();
    let mut blend = match (heard.mixing, heard.automix) {
        (true, _) => tr("AutoMix Loop Mix").to_owned(),
        (false, Some(0.0)) => tr("Automix").to_owned(),
        (false, Some(bars)) => fill("AutoMix ({bars} bars)", &[("bars", &bars)]),
        (false, None) if heard.crossfade > 0.0 => format!("Crossfade ({}s)", heard.crossfade),
        _ => tr("Bypassed").to_owned(),
    };
    if !heard.effects.is_empty() && heard.exclusive.is_none() {
        blend = format!("{blend} · {}", heard.effects.join(", "));
    }
    let gain = match heard.muted {
        true => tr("Muted (0%)").to_owned(),
        false => format!("{}%", heard.volume),
    };
    let api = match heard.exclusive {
        Some(_) => tr("WASAPI Exclusive"),
        None => SHARED,
    };
    let (verdict, accent) =
        stream.map_or((dash(), Accent::Muted), |stream| bit_exact(heard, stream));
    let format = stream.map_or_else(dash, |_| tr("Float32 PCM").to_owned());
    vec![
        row("Format", format),
        row("Sample rate", rate(MIX_KHZ)),
        row("Loudness", tr("Flat").to_owned()),
        row("Blend / FX", blend),
        row("Output gain", gain),
        row("Output API", api.to_owned()),
        Row {
            label: "Bit-exact",
            value: verdict,
            accent,
        },
    ]
}

fn device_rows(heard: &Heard) -> Vec<Row> {
    let out = heard.exclusive.as_ref();
    let device = out.map(|out| out.device.clone());
    let device = device.or_else(|| heard.speakers.clone());
    let transport = match out {
        Some(_) => tr("Windows WASAPI Exclusive · Direct Hardware").to_owned(),
        None => fill("Ciel · {OS}", &[("OS", &OS)]),
    };
    let mixer = match out {
        Some(out) => Row {
            label: tr("Mixer out"),
            value: format!("Bypassed ({}-bit · {})", out.bits, rate(out.khz)),
            accent: Accent::Good,
        },
        None => row("Mixer out", format!("{} · Stereo", rate(MIX_KHZ))),
    };
    vec![
        row(
            "Device",
            device.unwrap_or_else(|| tr("System Default").to_owned()),
        ),
        row("Transport", transport),
        mixer,
    ]
}

pub fn stages(heard: &Heard) -> Vec<Stage> {
    let stream = heard.stream.as_ref();
    let decoder = match stream.map(|s| s.codec.as_str()) {
        None => dash(),
        Some("opus") => "ropus (Opus)".to_owned(),
        Some("") => tr("Symphonia").to_owned(),
        Some(codec) => fill("Symphonia ({codec})", &[("codec", &codec)]),
    };
    let decoded = stream.map_or_else(dash, |_| tr("Float32 PCM").to_owned());
    let stage = |icon, title, rows| Stage { icon, title, rows };
    vec![
        stage("TextDocument", "Track Info", track_rows(stream)),
        stage(
            "Cpu",
            "Decoder",
            vec![row("Decoder", decoder), row("Output", decoded)],
        ),
        stage("SliderHorizontal3", "Resampler", resampler_rows(stream)),
        stage("Waveform", "DSP & Mixer", mixer_rows(heard)),
        stage("SpeakerWave2", "Output Device", device_rows(heard)),
    ]
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
