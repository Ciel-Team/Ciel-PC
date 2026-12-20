//! What the song menu does beyond playing: rating, playlists, history, sharing and Song Info.

use ciel_core::{
    links::{Preview, share},
    model::Track,
    youtube::Info,
};
use slint::{ComponentHandle, Model, SharedString};

use super::{Screen, list};
use crate::{
    Account, App, Browse, Icons, InfoRow, Lists, MenuRow, Menus, Music, Pages, Song as View, Toast,
    player::local::is_youtube,
};

pub(super) fn join(app: &App, screen: &Screen) {
    let view = app.global::<View>();
    /// Gives a button its own handle to the app.
    macro_rules! on {
        ($button:ident, |$on:ident $(, $value:ident)*| $does:expr) => {
            let $on = screen.clone();
            view.$button(move |$($value),*| $does);
        };
    }
    on!(on_link, |on, id| on
        .songs
        .get(&id)
        .and_then(|track| link(&track))
        .unwrap_or_default()
        .into());
    on!(on_load_rating, |on, id| load_rating(&on, id));
    on!(on_rate, |on, id, rating| rate(&on, id, rating));
    on!(on_load_playlists, |on, id| load_playlists(&on, &id));
    on!(on_add_to_playlist, |on, id, playlist| {
        add_to_playlist(&on, &id, playlist)
    });
    on!(on_remove, |on, id| remove(&on, &id));
    on!(on_load_info, |on, id| load_info(&on, &id));
}

fn link(track: &Track) -> Option<String> {
    let album = track.album.as_ref().and_then(|album| album.id.as_deref());
    let about = Preview {
        title: &track.title,
        by: &track.artist_line(),
        art: track.thumbnail.as_deref().unwrap_or_default(),
        album: album.unwrap_or_default(),
    };
    share("song", &track.video_id, about)
}

/// Whether the menu still belongs to this song.
fn is_open_for(app: &App, id: &str) -> bool {
    app.global::<Menus>().get_item().id == id
}

fn load_rating(screen: &Screen, id: SharedString) {
    let app = screen.window.unwrap();
    app.global::<View>().set_rating("".into());
    if !app.global::<Account>().get_signed_in() || !is_youtube(&id) {
        return;
    }
    let asked = id.clone();
    screen.ask(
        move |youtube| youtube.like(&asked),
        move |app, like| {
            if let (Ok(like), true) = (like, is_open_for(app, &id)) {
                app.global::<View>().set_rating(name(like).into());
            }
        },
    );
}

fn name(like: Option<bool>) -> &'static str {
    match like {
        Some(true) => "liked",
        Some(false) => "disliked",
        None => "none",
    }
}

/// "liked", "disliked" or "none". Shown at once, and taken back if YouTube says no.
fn rate(screen: &Screen, id: SharedString, rating: SharedString) {
    let app = screen.window.unwrap();
    let before = app.global::<View>().get_rating();
    show_rating(&app, &id, &rating);
    let like = match rating.as_str() {
        "liked" => Some(true),
        "disliked" => Some(false),
        _ => None,
    };
    // Disliking the song that plays moves on from it, as today.
    if like == Some(false) && app.global::<Music>().get_now().item.id == id {
        screen.player.edit(|queue, _| queue.next(false));
    }
    let rated = id.clone();
    screen.ask(
        move |youtube| youtube.set_like(&rated, like),
        move |app, done| {
            if done.is_err() {
                show_rating(app, &id, &before);
                let toast = app.global::<Toast>();
                toast.invoke_say("Couldn’t update your rating".into());
            }
        },
    );
}

fn show_rating(app: &App, id: &str, rating: &str) {
    if is_open_for(app, id) {
        app.global::<View>().set_rating(rating.into());
    }
    let music = app.global::<Music>();
    if music.get_now().item.id == id {
        music.set_liked(rating == "liked");
    }
}

/// One song, or with no id every song of the open album or playlist.
fn chosen(app: &App, id: &str) -> Vec<String> {
    match id {
        "" => app
            .global::<Lists>()
            .get_songs()
            .iter()
            .map(|song| song.id.into())
            .collect(),
        id => vec![id.into()],
    }
}

fn load_playlists(screen: &Screen, id: &str) {
    let app = screen.window.unwrap();
    let head = [
        MenuRow {
            id: "back".into(),
            text: "Back".into(),
            icon: app.global::<Icons>().get_chevron_left(),
            ..MenuRow::default()
        },
        MenuRow {
            kind: "heading".into(),
            text: "Add to Playlist".into(),
            ..MenuRow::default()
        },
    ];
    let only = |text: &str| MenuRow {
        text: text.into(),
        disabled: true,
        ..MenuRow::default()
    };
    let loading = head.clone().into_iter().chain([only("Loading…")]);
    app.global::<View>().set_playlists(list(loading));
    let first = chosen(&app, id).into_iter().next().unwrap_or_default();
    screen.ask(
        move |youtube| youtube.own_playlists(&first),
        move |app, playlists| {
            let mut rows = match &playlists {
                Err(_) => vec![only("Couldn’t load your playlists")],
                Ok(playlists) if playlists.is_empty() => vec![only("No playlists yet")],
                Ok(_) => Vec::new(),
            };
            let playlists = playlists.unwrap_or_default().into_iter();
            rows.extend(playlists.map(|playlist| MenuRow {
                id: playlist.id.unwrap_or_default().into(),
                text: playlist.name.into(),
                ..MenuRow::default()
            }));
            // The way back is there already, and its picture can't leave the window's thread.
            let shown = app.global::<View>().get_playlists();
            let head: Vec<_> = shown.iter().take(2).collect();
            app.global::<View>()
                .set_playlists(list(head.into_iter().chain(rows)));
        },
    );
}

fn add_to_playlist(screen: &Screen, id: &str, playlist: SharedString) {
    let app = screen.window.unwrap();
    let rows = app.global::<View>().get_playlists();
    let name = rows.iter().find(|row| row.id == playlist);
    let name = name.map(|row| row.text).unwrap_or_default();
    let songs = chosen(&app, id);
    let count = songs.len();
    screen.ask(
        move |youtube| youtube.add_to_playlist(&playlist, &songs),
        move |app, done| {
            let said = match done {
                Ok(()) if count > 1 => format!("Added {count} songs to {name}"),
                Ok(()) => format!("Added to {name}"),
                Err(_) => format!("Couldn’t add to {name}"),
            };
            app.global::<Toast>().invoke_say(said.into());
        },
    );
}

/// Takes a song out of the playlist or the history it is shown in.
fn remove(screen: &Screen, id: &str) {
    let Some(track) = screen.songs.get(id) else {
        return;
    };
    let app = screen.window.unwrap();
    let page = app.global::<Pages>().get_page();
    let listed = track.removal.is_some();
    screen.ask(
        move |youtube| match (&track.removal, &track.history_token) {
            (Some(row), _) => youtube.remove_from_playlist(&track.video_id, row),
            (_, Some(token)) => youtube.remove_from_history(token),
            _ => Err(anyhow::anyhow!("there is nothing to remove")),
        },
        move |app, done| {
            let said = match (done.is_ok(), listed) {
                (true, true) => "Removed from playlist",
                (true, false) => "Removed from history",
                (false, true) => "Couldn’t remove it from the playlist",
                (false, false) => "Couldn’t remove it from history",
            };
            app.global::<Toast>().invoke_say(said.into());
            if done.is_ok() && app.global::<Pages>().get_page() == page {
                if listed {
                    app.global::<Lists>().invoke_retry();
                } else {
                    app.global::<Browse>().invoke_retry();
                }
            }
        },
    );
}

fn load_info(screen: &Screen, id: &str) {
    let track = screen.songs.get(id).unwrap_or_else(|| Track {
        video_id: id.into(),
        ..Track::default()
    });
    let app = screen.window.unwrap();
    let view = app.global::<View>();
    view.set_info_failed(false);
    view.set_info_loading(true);
    view.set_info(list(info(&track, &Info::default())));
    let (id, asked) = (SharedString::from(id), track.clone());
    screen.ask(
        move |youtube| Ok(youtube.info(&asked)),
        move |app, found| {
            if !is_open_for(app, &id) {
                return;
            }
            let view = app.global::<View>();
            view.set_info_loading(false);
            view.set_info_failed(found.as_ref().map_or(true, |found| found.partial));
            view.set_info(list(info(&track, &found.unwrap_or_default())));
        },
    );
}

/// The first five always show, the rest only when known.
/// shortcut: which copy plays, its format and loudness join with phase 5's sound work.
fn info(track: &Track, found: &Info) -> Vec<InfoRow> {
    let row = |label: &str, value: Option<String>| InfoRow {
        label: label.into(),
        value: value.unwrap_or_default().into(),
        ..InfoRow::default()
    };
    let album = track.album.as_ref().map(|album| album.name.clone());
    let mut rows = vec![
        row("Album", found.album.clone().or(album)),
        row("Release date", found.released.clone()),
        row("Views", found.views.clone()),
        row("Likes", found.likes.clone()),
        row("Comments", found.comments.clone()),
    ];
    let id = InfoRow {
        copies: true,
        ..row(
            "Video ID",
            Some(track.video_id.clone()).filter(|id| is_youtube(id)),
        )
    };
    let extra = [
        row("Duration", track.duration_sec.map(super::clock)),
        row("Explicit", track.explicit.then(|| "Yes".into())),
        row("Plays", track.plays.clone()),
        id,
    ];
    rows.extend(extra.into_iter().filter(|row| !row.value.is_empty()));
    let credits = found.credits.iter();
    rows.extend(credits.map(|(role, names)| row(role, Some(names.clone()))));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_info_leaves_out_only_the_extras_it_lacks() {
        let track = Track {
            video_id: "abcdefghijk".into(),
            duration_sec: Some(65.0),
            ..Track::default()
        };
        let found = Info {
            views: Some("1.2M".into()),
            credits: vec![("Written by".into(), "Ann".into())],
            ..Info::default()
        };
        let rows = info(&track, &found);
        let labels: Vec<_> = rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Album",
                "Release date",
                "Views",
                "Likes",
                "Comments",
                "Duration",
                "Video ID",
                "Written by"
            ]
        );
        assert_eq!(
            (rows[2].value.as_str(), rows[5].value.as_str()),
            ("1.2M", "1:05")
        );
    }
}
