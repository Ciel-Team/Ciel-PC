//! Reads the format of an add-on's stream address, and compares two copies of a song.

use serde_json::Value;

const LOSSLESS: [&str; 8] = ["flac", "alac", "wav", "aiff", "ape", "wv", "dsf", "dff"];
/// Which codec names to trust, from a field or the address's extension.
const CODECS: [&str; 13] = [
    "flac", "alac", "wav", "aiff", "mp3", "aac", "he-aac", "m4a", "mp4", "ogg", "opus", "vorbis",
    "webm",
];
/// A lossy copy must be this many kbps better to be worth switching to.
const GAIN: f64 = 96.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    pub codec: Option<String>,
    pub kbps: Option<f64>,
    pub rate: Option<f64>,
    pub bits: Option<f64>,
    /// Dolby Atmos, which Ciel can't decode.
    pub atmos: bool,
}

/// Whether a quality label says lossless.
pub(super) fn says_lossless(label: &str) -> bool {
    let label = label.to_uppercase();
    let hints = [
        "LOSSLESS", "FLAC", "ALAC", "HI-RES", "HI_RES", "HIRES", "24-BIT", "16-BIT", "WAV",
    ];
    hints.iter().any(|hint| label.contains(hint))
}

/// The number written before a unit, as in "96 kHz" or "24-bit".
fn before(text: &str, unit: &str) -> Option<f64> {
    text.match_indices(unit).find_map(|(at, _)| {
        let head = text[..at].trim_end_matches([' ', '-']);
        let digits = head.rfind(|c: char| !c.is_ascii_digit() && c != '.');
        head[digits.map_or(0, |at| at + 1)..].parse().ok()
    })
}

impl Format {
    /// From the add-on's answer about a stream, the claim worth most first.
    pub(super) fn read(answer: &Value, address: &str) -> Self {
        let text = |key: &str| {
            answer[key]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_lowercase()
        };
        let number = |key: &str| {
            let value = &answer[key];
            let written = value.as_str().and_then(|text| text.trim().parse().ok());
            value.as_f64().or(written).filter(|n: &f64| *n > 0.0)
        };
        let label = ["quality", "streamQuality", "audioQuality", "format"].map(text);
        let label = label.join(" ");
        let known = |codec: String| CODECS.contains(&codec.as_str()).then_some(codec);
        let mime = text("mimeType");
        let mime = mime.split('/').next_back().unwrap_or_default();
        let mime = mime.split(';').next().unwrap_or_default().trim().to_owned();
        let atmos = ["atmos", "eac3-joc", "ec3-joc"];
        let atmos = atmos
            .iter()
            .any(|one| label.contains(one) || text("codec").contains(one));
        let path = address.split('?').next().unwrap_or_default();
        let extension = path.rsplit('.').next().unwrap_or_default().to_lowercase();
        let container = Some(text("container"))
            .filter(|one| ["flac", "wav", "mp3", "aiff"].contains(&one.as_str()));
        let codec = known(text("codec"))
            .or_else(|| known(text("fileCodec")))
            .or(container)
            .or_else(|| known(mime))
            .or_else(|| says_lossless(&label).then(|| "flac".to_owned()))
            .or_else(|| known(extension));
        // Bits per second or kbps, whichever was meant; nothing here exceeds 3000 kbps.
        let kbps = number("bitrate")
            .map(|rate| if rate > 3000.0 { rate / 1000.0 } else { rate })
            .or_else(|| before(&label, "kbps"));
        let rate = number("sampleRate")
            .map(|rate| if rate < 1000.0 { rate * 1000.0 } else { rate })
            .or_else(|| before(&label, "khz").map(|khz| khz * 1000.0));
        let bits = number("bitDepth")
            .or_else(|| before(&label, "bit").filter(|bits| (8.0..=32.0).contains(bits)));
        Self {
            codec,
            kbps,
            rate,
            bits,
            atmos,
        }
    }

    /// If there is nothing to go on, the answer is "unknown", not "lossy".
    pub fn lossless(&self) -> Option<bool> {
        let codec = self.codec.as_deref()?;
        Some(LOSSLESS.contains(&codec))
    }

    /// Lossless first, then depth and rate, then bitrate.
    pub fn better(&self, than: &Self) -> bool {
        let lossless = |one: &Self| one.lossless() == Some(true);
        let rank = |one: &Self| {
            let fine = lossless(one).then_some((one.bits, one.rate));
            (lossless(one), fine, one.kbps)
        };
        rank(self).partial_cmp(&rank(than)) == Some(std::cmp::Ordering::Greater)
    }

    /// Whether it is enough better than what is playing to switch mid-song.
    pub fn worth_swapping(&self, playing_kbps: Option<f64>) -> bool {
        let wider = self.kbps.zip(playing_kbps);
        self.lossless() == Some(true) || wider.is_some_and(|(new, old)| new - old >= GAIN)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_what_an_addon_says_and_ranks_it() {
        let flac = Format::read(
            &json!({ "quality": "24-bit 96 kHz FLAC" }),
            "https://a.test/x",
        );
        assert_eq!(flac.lossless(), Some(true));
        assert_eq!((flac.bits, flac.rate), (Some(24.0), Some(96_000.0)));
        let mp3 = Format::read(&json!({ "bitrate": 320_000 }), "https://a.test/x.mp3?t=1");
        assert_eq!((mp3.codec.as_deref(), mp3.kbps), (Some("mp3"), Some(320.0)));
        assert!(flac.better(&mp3) && !mp3.better(&flac));
        assert!(flac.worth_swapping(None));
        assert!(mp3.worth_swapping(Some(160.0)) && !mp3.worth_swapping(Some(256.0)));
    }
}
