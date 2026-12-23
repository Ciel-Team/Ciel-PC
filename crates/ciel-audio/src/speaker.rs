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

/// Another way to reach the speakers, such as Windows exclusive mode.
pub trait Outlet {
    /// The device went away, so the speakers must be opened again.
    fn lost(&self) -> bool;
}

/// Fills stereo sound for an [`Outlet`], left and right alternating.
pub type Fill = Box<dyn FnMut(&mut [f32]) + Send>;

enum Stream {
    // Kept only so the sound keeps playing.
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
    /// Plays through something else, at Ciel's own rate. `open` says why, if it cannot.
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
                // Some errors are just a late moment; the others mean the device is gone.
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

    /// For example, headphones were unplugged: open the speakers again.
    pub fn lost(&self) -> bool {
        match &self.stream {
            Stream::Usual(_) => self.lost.load(Relaxed),
            Stream::Other(outlet) => outlet.lost(),
        }
    }

    pub fn play(&self, voice: Voice) {
        self.order(Order::Play(voice));
    }

    /// Fades from the current song into this one.
    pub fn fade_to(&self, voice: Voice, seconds: f64) {
        self.order(Order::Fade(voice, seconds as f32));
    }

    /// Turns Karaoke on, sharing its state with the player, or turns it off.
    pub fn sing(&self, singing: Option<crate::karaoke::Singing>) {
        self.order(Order::Sing(singing));
    }

    /// Mixes from the song in front into the next, as `mix` plans.
    pub fn mix(&self, mix: crate::automix::Mix) {
        self.order(Order::Mix(Box::new(mix)));
    }

    /// Starts this the moment the current song ends; `None` cancels that.
    pub fn then(&self, voice: Option<Voice>) {
        self.order(Order::Then(voice));
    }

    pub fn stop(&self) {
        self.order(Order::Stop);
    }

    pub fn pause(&self, paused: bool) {
        self.order(Order::Pause(paused));
    }

    /// Audio Lab's settings. With everything off, sound passes through unchanged.
    pub fn set_lab(&self, settings: crate::lab::Settings) {
        self.order(Order::Lab(Box::new(settings)));
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f64) {
        self.order(Order::Volume(volume as f32));
    }

    fn order(&self, order: Order) {
        // Fails only once the device is gone, and `lost` reports that.
        let _ = self.orders.send(order);
    }
}
