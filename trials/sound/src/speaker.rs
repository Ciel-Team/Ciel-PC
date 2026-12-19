//! Sends samples to the computer's speakers.

use std::sync::mpsc::{SyncSender, sync_channel};

use anyhow::{Context, Result};
use cpal::{
    StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::decode::CHANNELS;

/// Sound plays for as long as the returned stream is kept.
pub fn open(sample_rate: u32, volume: f32) -> Result<(cpal::Stream, SyncSender<f32>)> {
    let device = cpal::default_host()
        .default_output_device()
        .context("no speakers found")?;
    let config = StreamConfig {
        channels: CHANNELS as u16,
        sample_rate,
        buffer_size: cpal::BufferSize::Default,
    };
    // Half a second of sound waits in line, so a slow moment isn't heard.
    let (send, receive) = sync_channel::<f32>(sample_rate as usize * CHANNELS / 2);
    let stream = device.build_output_stream(
        config,
        move |out: &mut [f32], _: &_| out.fill_with(|| receive.try_recv().unwrap_or(0.0) * volume),
        |error| eprintln!("speakers: {error}"),
        None,
    )?;
    stream.play()?;
    Ok((stream, send))
}
