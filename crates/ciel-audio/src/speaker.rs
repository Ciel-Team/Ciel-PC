//! The computer's speakers.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Sender, channel},
};

use anyhow::{Context, Result};
use cpal::{
    StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::{
    RATE,
    mix::{Mixer, Order, Voice},
};

/// Sound plays for as long as this is kept.
pub struct Speaker {
    _stream: cpal::Stream,
    orders: Sender<Order>,
    lost: Arc<AtomicBool>,
}

impl Speaker {
    pub fn open() -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("This computer has no speakers or headphones")?;
        let config = StreamConfig {
            channels: 2,
            sample_rate: RATE,
            buffer_size: cpal::BufferSize::Default,
        };
        let (orders, receive) = channel();
        let mut mixer = Mixer::new(receive);
        let lost = Arc::new(AtomicBool::new(false));
        let notice = lost.clone();
        let stream = device.build_output_stream(
            config,
            move |out: &mut [f32], _: &_| mixer.fill(out),
            move |error| {
                // Some of these are only a late moment; the rest mean the device went away.
                eprintln!("speakers: {error}");
                let late = matches!(error.kind(), cpal::ErrorKind::Xrun);
                notice.fetch_or(!late, Relaxed);
            },
            None,
        )?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            orders,
            lost,
        })
    }

    /// Headphones unplugged, say: open the speakers again.
    pub fn lost(&self) -> bool {
        self.lost.load(Relaxed)
    }

    pub fn play(&self, voice: Voice) {
        self.order(Order::Play(voice));
    }

    /// Fades from what is playing into this voice.
    pub fn fade_to(&self, voice: Voice, seconds: f64) {
        self.order(Order::Fade(voice, seconds as f32));
    }

    pub fn stop(&self) {
        self.order(Order::Stop);
    }

    pub fn pause(&self, paused: bool) {
        self.order(Order::Pause(paused));
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f64) {
        self.order(Order::Volume(volume as f32));
    }

    fn order(&self, order: Order) {
        // Only fails once the device is lost, and then `lost` says so.
        let _ = self.orders.send(order);
    }
}
