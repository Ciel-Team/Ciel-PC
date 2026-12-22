//! The keyboard's play keys, and the card macOS and Linux show for whatever is playing. On
//! Windows the app does this itself through `shell`, and there is nothing here to start.

#[cfg(not(windows))]
pub use system::Media;

/// How far a skip goes when the computer doesn't say.
pub const SKIP: f64 = 10.0;

/// What somebody pressed there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    /// To this second of the song.
    Seek(f64),
    /// This many seconds on, or back.
    Skip(f64),
    /// Bring the window forward.
    Raise,
    Quit,
}

/// The song, as the card shows it.
pub struct Card<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    /// A web address.
    pub cover: Option<&'a str>,
    pub seconds: u32,
}

#[cfg(windows)]
pub struct Media;

#[cfg(windows)]
impl Media {
    pub fn new(_pressed: impl Fn(Press) + Send + 'static) -> anyhow::Result<Self> {
        anyhow::bail!("Windows has its own media controls")
    }

    pub fn song(&mut self, _card: &Card) {}

    pub fn state(&mut self, _playing: Option<bool>, _seconds: u32) {}
}

#[cfg(not(windows))]
mod system {
    use std::time::Duration;

    use anyhow::{Result, anyhow};
    use souvlaki::{
        MediaControlEvent as Event, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig, SeekDirection,
    };

    use super::{Card, Press, SKIP};

    pub struct Media(MediaControls);

    impl Media {
        pub fn new(pressed: impl Fn(Press) + Send + 'static) -> Result<Self> {
            let config = PlatformConfig {
                dbus_name: "app.ciel.haze",
                display_name: "Ciel",
                hwnd: None,
            };
            let mut controls = MediaControls::new(config).map_err(|e| anyhow!("{e:?}"))?;
            controls
                .attach(move |event| {
                    if let Some(press) = press(event) {
                        pressed(press);
                    }
                })
                .map_err(|e| anyhow!("{e:?}"))?;
            Ok(Self(controls))
        }

        pub fn song(&mut self, card: &Card) {
            let mut shown = MediaMetadata {
                title: Some(card.title),
                artist: Some(card.artist),
                album: Some(card.album),
                cover_url: card.cover,
                duration: (card.seconds > 0).then(|| Duration::from_secs(card.seconds.into())),
            };
            if self.0.set_metadata(shown.clone()).is_err() {
                // A picture that can't be read mustn't keep the old song on the card.
                shown.cover_url = None;
                let _ = self.0.set_metadata(shown);
            }
        }

        /// `None` when there is no song.
        pub fn state(&mut self, playing: Option<bool>, seconds: u32) {
            let progress = Some(MediaPosition(Duration::from_secs(seconds.into())));
            let _ = self.0.set_playback(match playing {
                Some(true) => MediaPlayback::Playing { progress },
                Some(false) => MediaPlayback::Paused { progress },
                None => MediaPlayback::Stopped,
            });
        }
    }

    fn press(event: Event) -> Option<Press> {
        let signed = |way, seconds: f64| match way {
            SeekDirection::Forward => seconds,
            SeekDirection::Backward => -seconds,
        };
        Some(match event {
            Event::Play => Press::Play,
            Event::Pause | Event::Stop => Press::Pause,
            Event::Toggle => Press::Toggle,
            Event::Next => Press::Next,
            Event::Previous => Press::Previous,
            Event::SetPosition(to) => Press::Seek(to.0.as_secs_f64()),
            Event::Seek(way) => Press::Skip(signed(way, SKIP)),
            Event::SeekBy(way, by) => Press::Skip(signed(way, by.as_secs_f64())),
            Event::Raise => Press::Raise,
            Event::Quit => Press::Quit,
            _ => return None,
        })
    }
}
