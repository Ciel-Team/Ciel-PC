//! Startup input: `ciel://` links, and arguments passed on by a second copy.

use ciel_core::{
    links,
    player::{Source, SourceKind},
};
use ciel_runtime::player::local;
use dioxus::{desktop::window, prelude::*};
use tokio::sync::watch;

use crate::i18n::tr;
use crate::{
    nav::{Route, use_nav},
    player::MiniMode,
    state::{SearchText, use_runtime},
    ui::toast::use_toasts,
};

/// An invite link that was opened, for Listen Together to fill in.
#[derive(Clone, Copy)]
pub struct Invited(pub Signal<String>);

pub fn use_launches() {
    let runtime = use_runtime();
    let nav = use_nav();
    let toasts = use_toasts();
    let mut search = use_context::<SearchText>();
    let mut invited = use_context::<Invited>().0;
    let asked = use_context::<watch::Receiver<Vec<String>>>();
    let mini = use_context::<MiniMode>();

    // The page opened by the first Ciel link among these.
    let open = use_callback({
        let runtime = runtime.clone();
        move |args: Vec<String>| {
            if args.iter().any(|arg| arg == "--mini-player") {
                mini.open();
            }
            let Some(page) = args.iter().find_map(|arg| links::resolve(arg)) else {
                return;
            };
            if let Some(words) = links::searched(&page) {
                search.typed.set(words.clone());
                search.asked.set(words);
                nav.go(Route::Search);
            } else if page.starts_with("/invite/") {
                // Joining waits for a click.
                invited.set(format!("https://ciel.party{page}"));
                nav.go(Route::Party);
            } else if let Some(id) = page.strip_prefix("/watch?v=") {
                let (runtime, id) = (runtime.clone(), id.to_owned());
                spawn(async move {
                    let online = runtime.online().clone();
                    let found = tokio::task::spawn_blocking(move || online.youtube()?.links(&id));
                    match found.await {
                        Ok(Ok(track)) => {
                            let source = Source {
                                title: track.title.clone(),
                                kind: SourceKind::Other,
                                id: None,
                            };
                            runtime.play_one(track, source);
                        }
                        _ => toasts.say(tr("That song couldn’t be opened")),
                    }
                });
            } else if let Some(id) = page.strip_prefix("/album/") {
                nav.go(Route::Album(id.to_owned()));
            } else if let Some(id) = page.strip_prefix("/artist/") {
                nav.go(Route::Artist(id.to_owned()));
            } else if let Some(id) = page.strip_prefix("/playlist/") {
                nav.go(Route::Playlist(id.to_owned()));
            } else if let Some(id) = page.strip_prefix("/browse/") {
                nav.go(Route::Browse {
                    id: id.to_owned(),
                    params: None,
                    title: String::new(),
                });
            }
        }
    });

    use_future(move || {
        let mut asked = asked.clone();
        let runtime = runtime.clone();
        async move {
            // Our own links; our files are already playing.
            let first = asked.borrow_and_update().clone();
            open.call(first);
            while asked.changed().await.is_ok() {
                let args = asked.borrow_and_update().clone();
                let files = local::sound_files(&args);
                if !files.is_empty() {
                    runtime.play_files(&files);
                }
                let small = args.iter().any(|arg| arg == "--mini-player");
                open.call(args);
                if !small {
                    let window = window();
                    window.set_minimized(false);
                    window.set_visible(true);
                    window.set_focus();
                }
            }
        }
    });
}
