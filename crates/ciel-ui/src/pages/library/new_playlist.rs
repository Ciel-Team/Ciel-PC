//! The New Playlist row and its dialog.

use ciel_core::studio;
use ciel_runtime::own_library;
use dioxus::prelude::*;

use super::Row;
use crate::{
    i18n::tr,
    nav::{Route, use_nav},
    state::use_runtime,
    ui::{
        dialog::{Dialog, DialogButton, FIELD},
        suggestions::Suggestions,
    },
};

/// Makes a playlist and opens it: a private one on YouTube Music, or signed out, one here.
#[component]
pub(super) fn NewPlaylist() -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let mut open = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut problem = use_signal(String::new);
    let signed_in = runtime.online().cookies().is_some();
    let create = use_callback(move |()| {
        let title = name.peek().trim().to_owned();
        if title.is_empty() || *busy.peek() {
            return;
        }
        if runtime.online().cookies().is_none() {
            let page = own_library::new_playlist(runtime.online(), &title, Vec::new());
            open.set(false);
            name.set(String::new());
            nav.go(Route::Playlist(page));
            return;
        }
        busy.set(true);
        let online = runtime.online().clone();
        spawn(async move {
            let made = tokio::task::spawn_blocking(move || {
                online.youtube()?.create_playlist(&title, "", &[])
            });
            let made = made.await;
            busy.set(false);
            match made {
                Ok(Ok(id)) => {
                    open.set(false);
                    name.set(String::new());
                    nav.go(Route::Playlist(format!("VL{id}")));
                }
                Ok(Err(e)) => problem.set(format!("{e:#}")),
                Err(e) => problem.set(e.to_string()),
            }
        });
    });
    rsx! {
        Row { title: tr("New Playlist"), icon: "Plus", onclick: move |()| open.set(true) }
        if open() {
            Dialog {
                title: tr("New playlist"),
                description: match (problem().is_empty(), signed_in) {
                    (false, _) => problem(),
                    (true, true) => tr("Saved to YouTube Music, private.").to_owned(),
                    (true, false) => tr("Kept on this computer.").to_owned(),
                },
                onclose: move |()| open.set(false),
                actions: rsx! {
                    DialogButton { onclick: move |()| open.set(false), {tr("Cancel")} }
                    DialogButton {
                        primary: true,
                        disabled: busy() || name().trim().is_empty(),
                        onclick: move |()| create.call(()),
                        {tr("Create")}
                    }
                },
                input {
                    class: FIELD,
                    placeholder: tr("Playlist name"),
                    value: "{name}",
                    oninput: move |event| name.set(event.value()),
                    onkeydown: move |event| {
                        if event.key() == Key::Named(NamedKey::Enter) {
                            create.call(());
                        }
                    },
                }
                Suggestions {
                    options: studio::names(&name(), &[], &[]),
                    onpick: move |text| name.set(text),
                }
            }
        }
    }
}
