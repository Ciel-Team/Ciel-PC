//! The words, buttons and link at the top of an album or a playlist.

use ciel_core::{
    links::{Preview, share},
    model::ListPage,
    player::SourceKind,
    spotify::web_address,
};

use super::list;
use crate::{ListInfo, Named as NamedRow};

const FROM_SPOTIFY: &str =
    "From Spotify. Songs are matched to YouTube Music by title, artist and length.";

pub(super) fn info(page: &ListPage, kind: SourceKind) -> ListInfo {
    let artists = page.artists.iter().map(|artist| NamedRow {
        name: artist.name.as_str().into(),
        page: artist
            .id
            .as_ref()
            .map(|id| format!("/artist/{id}"))
            .unwrap_or_default()
            .into(),
    });
    let names: Vec<&str> = page.artists.iter().map(|a| a.name.as_str()).collect();
    let names = names.join(", ");
    let album = kind == SourceKind::Album;
    // Today's footer: an album's details and artists, a playlist's song count.
    let footer = match album {
        true => vec![page.subtitle.as_str(), page.meta.as_str(), names.as_str()],
        false => vec![page.meta.as_str()],
    };
    let line: Vec<&str> = [&page.subtitle, &page.meta]
        .into_iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    let spotify = web_address(&page.id);
    let from = spotify.is_some().then_some(FROM_SPOTIFY);
    ListInfo {
        album,
        spotify: spotify.is_some(),
        title: page.title.as_str().into(),
        artists: list(artists),
        line: line.join(" · ").into(),
        description: page.description.as_deref().unwrap_or_default().into(),
        art: page.thumbnail.as_deref().unwrap_or_default().into(),
        explicit: page.explicit,
        footer: list(
            footer
                .into_iter()
                .chain(from)
                .filter(|l| !l.is_empty())
                .map(Into::into),
        ),
        can_save: page.library.is_some(),
        saved: page.library.as_ref().is_some_and(|saved| saved.saved),
        share: spotify
            .unwrap_or_else(|| link(page, if album { "album" } else { "playlist" }))
            .into(),
    }
}

/// With a playlist's own cover only when anyone may open it, else its first song's.
fn link(page: &ListPage, kind: &str) -> String {
    let own = page.thumbnail.as_deref();
    let own = own.filter(|art| kind == "album" || !art.contains("/pl_c/"));
    let songs = page.tracks.first().and_then(|t| t.thumbnail.as_deref());
    let names: Vec<&str> = page.artists.iter().map(|a| a.name.as_str()).collect();
    let about = Preview {
        title: &page.title,
        by: &names.join(", "),
        art: own.or(songs).unwrap_or_default(),
        ..Preview::default()
    };
    share(kind, &page.id, about).unwrap_or_default()
}
