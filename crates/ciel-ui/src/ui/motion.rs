//! Moving covers, shown over the still picture.

use base64::{Engine, prelude::BASE64_STANDARD};
use ciel_core::apple::ArtistArt;
use ciel_core::model::Track;
use ciel_runtime::{Runtime, motion::Settings};
use dioxus::prelude::*;

use crate::{look::Looks, spotify::Spotify, state::use_runtime};

/// Whose moving cover.
#[derive(Clone, PartialEq)]
pub enum Of {
    Song(Box<Track>),
    /// The song's Canvas only, as behind the lyrics.
    Canvas(Box<Track>),
    Album {
        title: String,
        artists: String,
    },
}

/// Whether clips may move here at all: motion not reduced, and no data limit.
fn may_move(still: bool) -> bool {
    #[cfg(windows)]
    let metered = ciel_platform::windows::is_metered();
    #[cfg(not(windows))]
    let metered = false;
    !still && !metered
}

/// Whether Apple's moving pictures are wanted too.
fn wanted(runtime: &Runtime, still: bool) -> bool {
    may_move(still) && Settings::read(runtime.online()).motion
}

fn address(clip: Vec<u8>) -> String {
    format!("data:video/mp4;base64,{}", BASE64_STANDARD.encode(clip))
}

/// The clip's source: Spotify, else Ciel Canvas, else Apple.
fn find(
    runtime: &Runtime,
    spotify: Option<&Spotify>,
    of: &Of,
    still: bool,
) -> anyhow::Result<Option<String>> {
    if !may_move(still) {
        return Ok(None);
    }
    let (online, covers) = (runtime.online(), runtime.covers());
    let (track, apple) = match of {
        Of::Song(track) => (track, true),
        Of::Canvas(track) => (track, false),
        Of::Album { title, artists } => {
            if !wanted(runtime, still) {
                return Ok(None);
            }
            return Ok(covers.album(online, title, artists)?.map(address));
        }
    };
    if let Some(url) = spotify.and_then(|spotify| spotify.clip(runtime, track)) {
        return Ok(Some(url));
    }
    match covers.canvas(track) {
        Ok(Some(clip)) => return Ok(Some(address(clip))),
        Ok(None) => {}
        // Apple may still have one.
        Err(problem) => eprintln!("canvas: {problem:#}"),
    }
    if !apple || !wanted(runtime, still) {
        return Ok(None);
    }
    Ok(covers.song(online, track)?.map(address))
}

/// The clip once it has come, and nothing before or without one. Give it a `key` of its
/// song or album, so that another one starts over.
#[component]
pub fn Moving(
    of: Of,
    class: &'static str,
    /// Whether music is playing: a song's clip pauses with it.
    #[props(default)]
    playing: Option<bool>,
) -> Element {
    let runtime = use_runtime();
    let spotify = try_use_context::<Spotify>();
    let Looks(looks) = use_context();
    // If a Spotify clip fails, try the next source.
    let mut failed = use_signal(|| false);
    let clip = use_resource(move || {
        let (runtime, spotify, of) = (runtime.clone(), spotify.clone(), of.clone());
        let still = looks.read().reduce_motion;
        let skip = failed();
        async move {
            let found = tokio::task::spawn_blocking(move || {
                find(&runtime, spotify.as_ref().filter(|_| !skip), &of, still)
                    .inspect_err(|problem| eprintln!("moving cover: {problem:#}"))
                    .ok()?
            });
            found.await.ok().flatten()
        }
    });
    rsx! {
        if let Some(clip) = clip().flatten() {
            Clip {
                address: clip,
                class,
                playing,
                onerror: move |()| {
                    if !*failed.peek() {
                        failed.set(true);
                    }
                },
            }
        }
    }
}

#[component]
fn Clip(
    address: String,
    class: &'static str,
    #[props(!optional)] playing: Option<bool>,
    onerror: EventHandler<()>,
) -> Element {
    // Shown only once it can play, so it fades in over the still.
    let mut ready = use_signal(|| false);
    use_effect(use_reactive!(|(playing,)| {
        if let Some(playing) = playing {
            let act = if playing { "play" } else { "pause" };
            document::eval(&format!(
                "for (const clip of document.querySelectorAll('video[data-song-clip]')) clip.{act}()?.catch(() => {{}});"
            ));
        }
    }));
    rsx! {
        video {
            class,
            "data-ready": ready().then_some("true"),
            "data-song-clip": playing.map(|_| "true"),
            src: "{address}",
            autoplay: playing.unwrap_or(true),
            r#loop: true,
            muted: true,
            "playsinline": "true",
            "aria-hidden": "true",
            oncanplay: move |_| {
                ready.set(true);
                // The stylesheet gives a tall film, as Spotify's Canvas is, its own shape.
                document::eval("for (const clip of document.querySelectorAll('video[data-song-clip]')) clip.toggleAttribute('data-tall', clip.videoHeight > clip.videoWidth * 1.2);");
            },
            onerror: move |_| onerror.call(()),
        }
    }
}

/// Apple's artist artwork, and its animation as a `data:` URL when motion is allowed.
pub fn use_artist_art(name: String) -> Option<(ArtistArt, Option<String>)> {
    let runtime = use_runtime();
    let Looks(looks) = use_context();
    let art = use_resource(use_reactive!(|(name,)| {
        let runtime = runtime.clone();
        let still = looks.read().reduce_motion;
        async move {
            let found = tokio::task::spawn_blocking(move || {
                let online = runtime.online();
                if !Settings::read(online).artist_art {
                    return None;
                }
                let art = runtime.covers().artist(online, &name);
                let art = art
                    .inspect_err(|problem| eprintln!("Apple's artist page: {problem:#}"))
                    .ok()??;
                let motion = art.motion.as_ref().filter(|_| wanted(&runtime, still));
                let clip = motion.and_then(|motion| runtime.covers().clip(online, motion).ok());
                Some((art, clip.map(address)))
            });
            found.await.ok().flatten()
        }
    }));
    art.read().clone().flatten()
}
