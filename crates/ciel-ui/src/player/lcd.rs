//! The playing cover, for the player bar and the players it opens.

use crate::ui::art::picture;
use dioxus::prelude::*;

use crate::state::{Heard, use_runtime};

/// The current cover, loaded once per song.
pub fn use_art() -> Memo<Option<String>> {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let song = use_memo(move || {
        let now = heard.now.read();
        now.track
            .as_ref()
            .map(|t| (t.video_id.clone(), t.thumbnail.clone()))
    });
    use_memo(move || {
        let (id, thumbnail) = song.read().clone()?;
        picture(thumbnail.as_deref(), runtime.cover(&id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_shows_its_own_cover_and_a_song_online_its_address() {
        let png: std::sync::Arc<[u8]> = b"\x89PNG rest".to_vec().into();
        assert!(
            picture(Some("cover:x"), Some(png))
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert_eq!(
            picture(Some("https://a/b"), None).as_deref(),
            Some("https://a/b")
        );
        assert_eq!(picture(Some("cover:x"), None), None);
    }
}
