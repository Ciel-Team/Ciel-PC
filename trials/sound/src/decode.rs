//! Turns a WebM/Opus or MP4/AAC stream into sound samples.

use std::io::{Seek, SeekFrom};

use anyhow::{Context, Result, ensure};
use ropus::{Channels, DecodeMode, Decoder};
use symphonia::core::{
    codecs::audio::{AudioCodecParameters, AudioDecoder, well_known::CODEC_ID_OPUS},
    formats::{FormatReader, SeekMode, SeekTo, TrackType},
    io::{MediaSource, MediaSourceStream},
    units::{Time, TimeBase},
};

pub const CHANNELS: usize = 2;
/// Opus always decodes at this rate.
const OPUS_RATE: u32 = 48_000;
/// The longest an Opus packet may be: 120 ms.
const LONGEST_PACKET: usize = OPUS_RATE as usize * 120 / 1000 * CHANNELS;

enum Codec {
    /// Symphonia reads WebM but has no Opus decoder of its own.
    Opus(Box<Decoder>),
    Other(Box<dyn AudioDecoder>),
}

pub struct Sound {
    pub sample_rate: u32,
    /// `None` only if reopening the song failed.
    reader: Option<Box<dyn FormatReader>>,
    ended: bool,
    codec: Codec,
    track: u32,
    time_base: TimeBase,
    samples: Vec<f32>,
}

impl Sound {
    pub fn open(source: impl MediaSource + 'static) -> Result<Self> {
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let reader = read_container(stream)?;
        let track = reader
            .default_track(TrackType::Audio)
            .context("no sound in the file")?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio());
        let (codec, sample_rate) = open_codec(params.context("unknown kind of sound")?)?;
        let (track, time_base) = (track.id, track.time_base.context("no clock in the file")?);
        Ok(Self {
            sample_rate,
            reader: Some(reader),
            ended: false,
            codec,
            track,
            time_base,
            samples: Vec::new(),
        })
    }

    pub fn codec(&self) -> &'static str {
        match self.codec {
            Codec::Opus(_) => "Opus",
            Codec::Other(_) => "AAC ",
        }
    }

    /// The next stretch of stereo samples and the second it starts at, or `None` at the end.
    pub fn next(&mut self) -> Result<Option<(f64, &[f32])>> {
        let reader = self.reader.as_mut().context("the song is closed")?;
        while let Some(packet) = reader.next_packet()? {
            if packet.track_id != self.track {
                continue;
            }
            match &mut self.codec {
                Codec::Opus(decoder) => {
                    self.samples.resize(LONGEST_PACKET, 0.0);
                    let frames = decoder.decode_float(
                        &packet.data,
                        &mut self.samples,
                        DecodeMode::Normal,
                    )?;
                    self.samples.truncate(frames * CHANNELS);
                }
                Codec::Other(decoder) => {
                    decoder
                        .decode(&packet)?
                        .copy_to_vec_interleaved(&mut self.samples);
                }
            }
            let at = self
                .time_base
                .calc_time_saturating(packet.pts)
                .as_secs_f64();
            return Ok(Some((at, &self.samples)));
        }
        self.ended = true;
        Ok(None)
    }

    pub fn seek(&mut self, seconds: f64) -> Result<()> {
        let time = Time::try_from_secs_f64(seconds).context("not a time")?;
        if self.ended {
            // Symphonia 0.6.1 can't seek once it has read past the end, so start the file over.
            let mut stream = self
                .reader
                .take()
                .context("the song is closed")?
                .into_inner();
            stream.seek(SeekFrom::Start(0))?;
            self.reader = Some(read_container(stream)?);
            self.ended = false;
        }
        let reader = self.reader.as_mut().context("the song is closed")?;
        reader.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time,
                track_id: Some(self.track),
            },
        )?;
        match &mut self.codec {
            Codec::Opus(decoder) => **decoder = opus()?,
            Codec::Other(decoder) => decoder.reset(),
        }
        Ok(())
    }
}

fn read_container(stream: MediaSourceStream<'static>) -> Result<Box<dyn FormatReader>> {
    let defaults = (Default::default(), Default::default(), Default::default());
    Ok(symphonia::default::get_probe().probe(&defaults.0, stream, defaults.1, defaults.2)?)
}

fn opus() -> Result<Decoder> {
    Ok(Decoder::new(OPUS_RATE, Channels::Stereo)?)
}

fn open_codec(params: &AudioCodecParameters) -> Result<(Codec, u32)> {
    if params.codec == CODEC_ID_OPUS {
        return Ok((Codec::Opus(Box::new(opus()?)), OPUS_RATE));
    }
    // shortcut: stereo only, YouTube's AAC always is; the real player must mix other layouts down.
    ensure!(
        params
            .channels
            .as_ref()
            .is_some_and(|c| c.count() == CHANNELS),
        "not stereo"
    );
    let decoder =
        symphonia::default::get_codecs().make_audio_decoder(params, &Default::default())?;
    Ok((
        Codec::Other(decoder),
        params.sample_rate.context("no sample rate")?,
    ))
}
