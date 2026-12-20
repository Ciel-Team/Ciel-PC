//! The media keys, and the song Windows shows with them.

use anyhow::Result;
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
        SystemMediaTransportControls, SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    },
    Storage::Streams::RandomAccessStreamReference,
    Win32::{Foundation::HWND, System::WinRT::ISystemMediaTransportControlsInterop},
    core::{HSTRING, Ref, factory},
};

use super::Press;

/// Windows counts time in tenths of a microsecond.
const TICKS: i64 = 10_000_000;

/// What Windows shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The cover's web address, if it has one.
    pub art: String,
    pub playing: bool,
    pub has_next: bool,
    pub position: i32,
    pub duration: i32,
}

pub struct MediaKeys {
    controls: SystemMediaTransportControls,
    shown: Card,
}

impl MediaKeys {
    /// `pressed` is called on threads of Windows' own.
    pub fn new(window: isize, pressed: impl Fn(Press) + Send + Sync + 'static) -> Result<Self> {
        let interop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: the window is open, and these belong to it until it closes.
        let controls: SystemMediaTransportControls =
            unsafe { interop.GetForWindow(HWND(window as _)) }?;
        let pressed = std::sync::Arc::new(pressed);
        let on = pressed.clone();
        controls.ButtonPressed(&TypedEventHandler::new(
            move |_, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                let press = match args.ok()?.Button()? {
                    Button::Play => Press::Play,
                    Button::Pause | Button::Stop => Press::Pause,
                    Button::Next => Press::Next,
                    Button::Previous => Press::Previous,
                    _ => return Ok(()),
                };
                on(press);
                Ok(())
            },
        ))?;
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_, args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
                let to = args.ok()?.RequestedPlaybackPosition()?.Duration;
                pressed(Press::Seek(to as f64 / TICKS as f64));
                Ok(())
            },
        ))?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetIsEnabled(false)?;
        Ok(Self {
            controls,
            shown: Card::default(),
        })
    }

    pub fn show(&mut self, card: &Card) -> Result<()> {
        if self.shown == *card {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.shown, card.clone());
        let on = !card.title.is_empty();
        self.controls.SetIsEnabled(on)?;
        if !on {
            self.controls.DisplayUpdater()?.ClearAll()?;
            return Ok(());
        }
        self.controls.SetIsNextEnabled(card.has_next)?;
        self.controls.SetPlaybackStatus(if card.playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })?;
        let words = |c: &Card| {
            (
                c.title.clone(),
                c.artist.clone(),
                c.album.clone(),
                c.art.clone(),
            )
        };
        if words(&before) != words(card) {
            let shown = self.controls.DisplayUpdater()?;
            shown.ClearAll()?;
            shown.SetType(MediaPlaybackType::Music)?;
            let music = shown.MusicProperties()?;
            music.SetTitle(&HSTRING::from(&card.title))?;
            music.SetArtist(&HSTRING::from(&card.artist))?;
            music.SetAlbumTitle(&HSTRING::from(&card.album))?;
            if card.art.starts_with("https://") {
                let art = Uri::CreateUri(&HSTRING::from(&card.art))?;
                shown.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&art)?)?;
            }
            shown.Update()?;
        }
        let seconds = |s: i32| TimeSpan {
            Duration: i64::from(s) * TICKS,
        };
        let time = SystemMediaTransportControlsTimelineProperties::new()?;
        time.SetMaxSeekTime(seconds(card.duration))?;
        time.SetEndTime(seconds(card.duration))?;
        time.SetPosition(seconds(card.position.min(card.duration)))?;
        self.controls.UpdateTimelineProperties(&time)?;
        Ok(())
    }
}
