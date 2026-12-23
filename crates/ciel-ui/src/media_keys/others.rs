//! Now Playing on macOS, MPRIS on Linux.

use ciel_platform::media::{Card, Media, Press};
use ciel_runtime::player::Now;
use tokio::sync::mpsc::UnboundedSender;

/// Last values sent to the card, so only changes are sent.
pub struct Keys {
    media: Option<Media>,
    song: (String, u32),
    state: (bool, Option<u32>),
}

impl Keys {
    pub fn new(say: UnboundedSender<Press>) -> Self {
        let media = Media::new(move |pressed| {
            let _ = say.send(pressed);
        });
        Self {
            media: media
                .inspect_err(|problem| eprintln!("No media controls: {problem:#}"))
                .ok(),
            song: Default::default(),
            state: (false, None),
        }
    }

    pub fn show(&mut self, now: &Now, _has_next: bool) {
        let Some(media) = &mut self.media else { return };
        let track = now.track.as_ref();
        let id = track.map_or_else(String::new, |t| t.video_id.clone());
        if self.song != (id.clone(), now.duration) {
            let artist = track.map_or_else(String::new, |t| t.artist_line());
            media.song(&Card {
                title: track.map_or("", |t| &t.title),
                artist: &artist,
                album: track.and_then(|t| t.album.as_ref()).map_or("", |a| &a.name),
                cover: track
                    .and_then(|t| t.thumbnail.as_deref())
                    .filter(|art| art.starts_with("http")),
                seconds: now.duration,
            });
            self.song = (id, now.duration);
            // A new card is empty, so send the position again.
            self.state = (false, None);
        }
        let state = (now.playing, Some(now.position));
        if self.state != state {
            media.state(track.map(|_| now.playing), now.position);
            self.state = state;
        }
    }
}
