//! What the pipeline reads: Stats for Nerds' words for the stream, and the output's.

/// What Stats for Nerds says of the stream: "opus · 48 kHz · 160 kbps · Stereo · itag 251 ·
/// YouTube (visionOS)", or "FLAC · 44.1 kHz · 16-bit · Stereo · Local Storage".
#[derive(Debug, Default, PartialEq)]
pub(super) struct Stream {
    pub(super) codec: String,
    pub(super) khz: Option<f64>,
    pub(super) kbps: Option<u32>,
    pub(super) bits: Option<u32>,
    pub(super) channels: Option<u32>,
    pub(super) itag: Option<String>,
    pub(super) source: String,
}

pub(super) fn facts(about: &str) -> Option<Stream> {
    // A note such as "Measuring the stream…" isn't a stream's words yet.
    if !about.contains(" · ") {
        return None;
    }
    let parts: Vec<&str> = about.split(" · ").collect();
    let mut stream = Stream::default();
    for (at, part) in parts.iter().enumerate() {
        if let Some(khz) = part.strip_suffix(" kHz") {
            stream.khz = khz.parse().ok();
        } else if let Some(kbps) = part.strip_suffix(" kbps") {
            stream.kbps = kbps.parse().ok();
        } else if let Some(bits) = part.strip_suffix("-bit") {
            stream.bits = bits.parse().ok();
        } else if let Some(itag) = part.strip_prefix("itag ") {
            stream.itag = Some(itag.to_owned());
        } else if *part == "Mono" || *part == "Stereo" || part.ends_with(" channels") {
            stream.channels = match *part {
                "Mono" => Some(1),
                "Stereo" => Some(2),
                more => more.split(' ').next().and_then(|n| n.parse().ok()),
            };
        } else if at == 0 && parts.len() > 1 {
            stream.codec = (*part).to_owned();
        } else {
            stream.source = (*part).to_owned();
        }
    }
    Some(stream)
}

/// Windows' exclusive output, from "Active: Speakers (…) · 24-bit / 48 kHz".
#[derive(Debug, PartialEq)]
pub(super) struct Exclusive {
    pub(super) device: String,
    pub(super) bits: u32,
    pub(super) khz: f64,
}

pub(super) fn exclusive(output: &str) -> Option<Exclusive> {
    let (device, format) = output.strip_prefix("Active: ")?.rsplit_once(" · ")?;
    let (bits, khz) = format.split_once(" / ")?;
    Some(Exclusive {
        device: device.to_owned(),
        bits: bits
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()?,
        khz: khz.strip_suffix(" kHz")?.parse().ok()?,
    })
}
