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

/// The name of the speakers Windows plays through unless told otherwise.
pub fn default_speakers() -> Option<String> {
    let device = cpal::default_host().default_output_device()?;
    device
        .description()
        .ok()
        .map(|about| about.name().to_owned())
}

/// A way to the speakers other than the usual one, such as Windows' exclusive output.
pub trait Outlet {
    /// The device went away, so the speakers must be opened again.
    fn lost(&self) -> bool;
}

/// Fills interleaved stereo sound for an [`Outlet`].
pub type Fill = Box<dyn FnMut(&mut [f32]) + Send>;

enum Stream {
    // Kept only so the sound goes on.
    Usual(#[allow(dead_code)] cpal::Stream),
    Other(Box<dyn Outlet>),
}

/// Sound plays for as long as this is kept.
pub struct Speaker {
    stream: Stream,
    orders: Sender<Order>,
    lost: Arc<AtomicBool>,
}

impl Speaker {
    /// Through something else, at Ciel's own rate. `open` says why, if it can't.
    pub fn open_through(open: impl FnOnce(u32, Fill) -> Result<Box<dyn Outlet>>) -> Result<Self> {
        let (orders, receive) = channel();
        let mut mixer = Mixer::new(receive);
        let outlet = open(RATE, Box::new(move |out| mixer.fill(out)))?;
        Ok(Self {
            stream: Stream::Other(outlet),
            orders,
            lost: Arc::default(),
        })
    }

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
            stream: Stream::Usual(stream),
            orders,
            lost,
        })
    }

    /// Headphones unplugged, say: open the speakers again.
    pub fn lost(&self) -> bool {
        match &self.stream {
            Stream::Usual(_) => self.lost.load(Relaxed),
            Stream::Other(outlet) => outlet.lost(),
        }
    }

    pub fn play(&self, voice: Voice) {
        self.order(Order::Play(voice));
    }

    /// Fades from what is playing into this voice.
    pub fn fade_to(&self, voice: Voice, seconds: f64) {
        self.order(Order::Fade(voice, seconds as f32));
    }

    /// Karaoke on with what it shares with the player, or off.
    pub fn sing(&self, singing: Option<crate::karaoke::Singing>) {
        self.order(Order::Sing(singing));
    }

    /// Mixes from the song in front into the next, as `mix` plans.
    pub fn mix(&self, mix: crate::automix::Mix) {
        self.order(Order::Mix(Box::new(mix)));
    }

    /// Starts this the moment what is in front runs out; `None` takes it back.
    pub fn then(&self, voice: Option<Voice>) {
        self.order(Order::Then(voice));
    }

    pub fn stop(&self) {
        self.order(Order::Stop);
    }

    pub fn pause(&self, paused: bool) {
        self.order(Order::Pause(paused));
    }

    /// Audio Lab's settings; turned all off, sound passes untouched.
    pub fn set_lab(&self, settings: crate::lab::Settings) {
        self.order(Order::Lab(Box::new(settings)));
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
