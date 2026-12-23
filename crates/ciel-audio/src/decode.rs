//! Decodes a song file (WebM, MP4, FLAC, MP3, WAV, AIFF or Ogg) into stereo sound at one
//! fixed rate.

use std::io::{Seek, SeekFrom};

use anyhow::{Context, Result};
use ropus::{Channels, DecodeMode, Decoder};
use symphonia::core::{
    codecs::audio::{AudioCodecParameters, AudioDecoder, well_known::CODEC_ID_OPUS},
    formats::{FormatReader, SeekMode, SeekTo, TrackType},
    io::{MediaSource, MediaSourceStream},
    units::{Time, TimeBase},
};

use crate::{Frame, RATE, resample::Resampler};

/// The longest an Opus packet may be, 120 ms, in stereo samples.
const LONGEST_PACKET: usize = RATE as usize * 120 / 1000 * 2;
/// Opus needs this many seconds before a seek point to sound right.
const RUN_UP: f64 = 0.08;

enum Codec {
    /// Symphonia reads WebM but cannot decode Opus, so this does.
    Opus(Box<Decoder>),
    Other(Box<dyn AudioDecoder>, usize),
}

/// The file's original format, shown in the Audio Pipeline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    /// Symphonia's short name, such as `flac` or `opus`.
    pub codec: String,
    pub rate: u32,
    pub channels: usize,
    /// Only lossless formats have a bit depth.
    pub bits: Option<u32>,
}

pub struct Sound {
    pub(crate) format: Format,
    /// `None` only if reopening the file failed.
    reader: Option<Box<dyn FormatReader>>,
    ended: bool,
    codec: Codec,
    rate: u32,
    track: u32,
    time_base: TimeBase,
    resampler: Resampler,
    samples: Vec<f32>,
    /// After a jump, sound before this second is skipped.
    from: f64,
}

impl Sound {
    pub fn open(source: impl MediaSource + 'static) -> Result<Self> {
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let reader = read_container(stream)?;
        let track = reader
            .default_track(TrackType::Audio)
            .context("no sound in the file")?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio());
        let (codec, format) = open_codec(params.context("unknown kind of sound")?)?;
        let rate = format.rate;
        let (track, time_base) = (track.id, track.time_base.context("no clock in the file")?);
        Ok(Self {
            format,
            reader: Some(reader),
            ended: false,
            codec,
            rate,
            track,
            time_base,
            resampler: Resampler::new(rate, RATE),
            samples: Vec::new(),
            from: 0.0,
        })
    }

    /// The next stretch of sound, or `None` at the end.
    pub fn next(&mut self) -> Result<Option<Vec<Frame>>> {
        let reader = self.reader.as_mut().context("the song is closed")?;
        while let Some(packet) = reader.next_packet()? {
            if packet.track_id != self.track {
                continue;
            }
            let channels = match &mut self.codec {
                Codec::Opus(decoder) => {
                    self.samples.resize(LONGEST_PACKET, 0.0);
                    let frames = decoder.decode_float(
                        &packet.data,
                        &mut self.samples,
                        DecodeMode::Normal,
                    )?;
                    self.samples.truncate(frames * 2);
                    2
                }
                Codec::Other(decoder, channels) => {
                    decoder
                        .decode(&packet)?
                        .copy_to_vec_interleaved(&mut self.samples);
                    *channels
                }
            };
            let at = self.time_base.calc_time_saturating(packet.pts);
            let mut early = (self.from - at.as_secs_f64()) * f64::from(self.rate);
            // The other decoders have already cut the encoder's silent lead-in, which
            // this time stamp still counts. The Opus decoder cuts nothing.
            if let Codec::Other(..) = self.codec {
                early -= packet.trim_start.get() as f64;
            }
            let frames = self.samples.chunks_exact(channels).map(to_stereo);
            let frames: Vec<Frame> = frames.skip(early.max(0.0).round() as usize).collect();
            return Ok(Some(self.resampler.push(&frames)));
        }
        if self.ended {
            return Ok(None);
        }
        self.ended = true;
        Ok(Some(self.resampler.finish()))
    }

    pub fn seek(&mut self, seconds: f64) -> Result<()> {
        if self.ended {
            // Symphonia 0.6.1 cannot seek once it has read past the end, so open the file
            // again.
            let reader = self.reader.take().context("the song is closed")?;
            let mut stream = reader.into_inner();
            stream.seek(SeekFrom::Start(0))?;
            self.reader = Some(read_container(stream)?);
            self.ended = false;
        }
        let start = (seconds - RUN_UP).max(0.0);
        let to = SeekTo::Time {
            time: Time::try_from_secs_f64(start).context("not a time")?,
            track_id: Some(self.track),
        };
        let reader = self.reader.as_mut().context("the song is closed")?;
        reader.seek(SeekMode::Accurate, to)?;
        match &mut self.codec {
            Codec::Opus(decoder) => **decoder = opus()?,
            Codec::Other(decoder, _) => decoder.reset(),
        }
        self.resampler = Resampler::new(self.rate, RATE);
        self.from = seconds;
        Ok(())
    }
}

/// Mono plays on both sides. Surround keeps its front pair and adds the centre and back
/// to it, turned down so the total still fits. The bass channel is left out, as usual.
fn to_stereo(sample: &[f32]) -> Frame {
    const QUIETER: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match *sample {
        [both] => [both, both],
        [left, right] => [left, right],
        [left, right, centre] => [left, right].map(|s| (s + centre * QUIETER) / (1.0 + QUIETER)),
        [left, right, centre, _, back_left, back_right, ..] => {
            [(left, back_left), (right, back_right)]
                .map(|(front, back)| (front + (centre + back) * QUIETER) / (1.0 + 2.0 * QUIETER))
        }
        [left, right, ..] => [left, right],
        [] => [0.0; 2],
    }
}

pub(crate) fn read_container(stream: MediaSourceStream<'static>) -> Result<Box<dyn FormatReader>> {
    let defaults = (Default::default(), Default::default(), Default::default());
    Ok(symphonia::default::get_probe().probe(&defaults.0, stream, defaults.1, defaults.2)?)
}

fn opus() -> Result<Decoder> {
    Ok(Decoder::new(RATE, Channels::Stereo)?)
}

fn open_codec(params: &AudioCodecParameters) -> Result<(Codec, Format)> {
    if params.codec == CODEC_ID_OPUS {
        let channels = params.channels.as_ref().map_or(2, |c| c.count().max(1));
        let format = Format {
            codec: "opus".into(),
            rate: RATE,
            channels,
            bits: None,
        };
        return Ok((Codec::Opus(Box::new(opus()?)), format));
    }
    let decoder =
        symphonia::default::get_codecs().make_audio_decoder(params, &Default::default())?;
    let channels = params
        .channels
        .as_ref()
        .context("no channels")?
        .count()
        .max(1);
    let format = Format {
        codec: decoder.codec_info().short_name.into(),
        rate: params.sample_rate.context("no sample rate")?,
        channels,
        bits: params.bits_per_sample,
    };
    Ok((Codec::Other(decoder, channels), format))
}

pub fn decode_all(source: impl MediaSource + 'static) -> Result<Vec<Frame>> {
    decode_start(source, usize::MAX)
}

/// The first `most` frames, or all there are, reading no further than that.
pub fn decode_start(source: impl MediaSource + 'static, most: usize) -> Result<Vec<Frame>> {
    let mut sound = Sound::open(source)?;
    let mut all = Vec::new();
    while all.len() < most
        && let Some(frames) = sound.next()?
    {
        all.extend(frames);
    }
    all.truncate(most);
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_becomes_stereo_without_getting_louder() {
        assert_eq!(to_stereo(&[0.5]), [0.5, 0.5]);
        assert_eq!(to_stereo(&[0.1, 0.2]), [0.1, 0.2]);
        for channels in 1..=8 {
            let [left, right] = to_stereo(&vec![1.0; channels]);
            assert!(left <= 1.0001 && right <= 1.0001, "{channels}");
        }
    }

    #[test]
    fn a_trimmed_mp3_loses_its_lead_in_and_padding_and_nothing_else() {
        // A silent MPEG-1 Layer III frame: 48 kHz, 192 kbit/s, 1152 samples in 576 bytes.
        let mut frame = [0; 576];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0xb4, 0x00]);
        // LAME's header frame: four sound frames, 1105 samples of lead-in, 471 of padding.
        let mut info = frame;
        info[36..40].copy_from_slice(b"Info");
        info[43] = 1;
        info[47] = 4;
        info[48..57].copy_from_slice(b"LAME3.100");
        info[69..72].copy_from_slice(&((576_u32 << 12) | 1000).to_be_bytes()[1..]);
        let file = [info, frame, frame, frame, frame].concat();
        let frames = decode_all(std::io::Cursor::new(file)).unwrap().len();
        assert_eq!(frames, 4 * 1152 - 1105 - 471);
    }

    /// Every file in `CIEL_SAMPLES` decodes to sound: one of each kind Ciel plays.
    #[test]
    #[ignore = "needs a folder of sample files: CIEL_SAMPLES=<folder>"]
    fn every_kind_of_file_decodes() {
        let folder = std::env::var("CIEL_SAMPLES").expect("CIEL_SAMPLES");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let frames = decode_all(std::fs::File::open(&path).unwrap()).unwrap();
            let seconds = frames.len() as f64 / f64::from(crate::RATE);
            let loudest = frames.iter().flatten().fold(0.0_f32, |m, s| m.max(s.abs()));
            println!("{}: {seconds:.1} s, peak {loudest:.2}", path.display());
            assert!(seconds > 0.5 && loudest > 0.01, "{}", path.display());
        }
    }
}
