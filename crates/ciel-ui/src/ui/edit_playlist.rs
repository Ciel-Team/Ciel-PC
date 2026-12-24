//! A playlist's name, description and cover, and the dialog that changes them.

use std::sync::Arc;

use ciel_core::{feed::genres, model::ListPage, studio};
use ciel_runtime::own_library::{self, PLAYLIST};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    icons::Icon,
    state::use_runtime,
    ui::{
        art::Art,
        detail::CIRCLE,
        dialog::{Dialog, DialogButton, FIELD},
        suggestions::Suggestions,
        toast::use_toasts,
    },
};

/// Artists asked about: MusicBrainz takes a second and a half for each.
const ASKED: usize = 5;

const SMALL: &str =
    "rounded-pill bg-quaternary px-3 py-1.5 type-callout text-primary hover:bg-tertiary";

/// The pencil button. `onsaved` says whether the account's own copy changed.
#[component]
pub fn EditPlaylist(page: ReadSignal<Arc<ListPage>>, onsaved: EventHandler<bool>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut open = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut about = use_signal(String::new);
    let mut cover = use_signal(|| None::<String>);
    let mut removed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    // What the songs' artists play, to suggest names and descriptions from.
    let mut played = use_signal(Vec::<String>::new);
    let start = use_callback({
        let runtime = runtime.clone();
        move |()| {
            let now = page.peek();
            let look = own_library::look(runtime.online(), &now.id).unwrap_or_default();
            name.set(now.title.clone());
            about.set(now.description.clone().unwrap_or_default());
            cover.set(look.cover);
            removed.set(false);
            open.set(true);
            let by = studio::artists(&heard(&now));
            let by: Vec<(String, u64)> = by.into_iter().take(ASKED).map(|a| (a, 1)).collect();
            spawn(async move {
                let found = tokio::task::spawn_blocking(move || genres::known(&by));
                played.set(found.await.unwrap_or_default());
            });
        }
    });
    let choose = move |_| {
        spawn(async move {
            let file = rfd::AsyncFileDialog::new()
                .add_filter(tr("Pictures"), &["jpg", "jpeg", "png", "webp"])
                .pick_file()
                .await;
            let Some(file) = file else {
                return;
            };
            let picture = file.read().await;
            match tokio::task::spawn_blocking(move || own_library::cover(&picture)).await {
                Ok(Ok(made)) => cover.set(Some(made)),
                _ => toasts.say(tr("Couldn’t read that picture")),
            }
        });
    };
    let save = use_callback(move |()| {
        let now = page.peek().clone();
        let online = runtime.online().clone();
        let title = name.peek().trim().to_owned();
        let words = about.peek().trim().to_owned();
        let renamed = (!title.is_empty() && title != now.title).then(|| title.clone());
        let before = now.description.as_deref().unwrap_or_default().trim();
        let reworded = (words != before).then_some(words);
        let mut look = own_library::look(&online, &now.id).unwrap_or_default();
        look.id.clone_from(&now.id);
        look.cover = cover.peek().clone();
        if !now.owned {
            if now.id.starts_with(PLAYLIST) {
                if let Some(title) = renamed {
                    own_library::rename(&online, &now.id, &title);
                }
            } else if title.is_empty() {
                // Someone else's: nothing typed shows their name again.
                look.title = None;
            } else if renamed.is_some() {
                look.title = renamed;
            }
            if let Some(words) = reworded {
                look.about = (!words.is_empty()).then_some(words);
            }
            own_library::set_look(&online, look);
            open.set(false);
            onsaved.call(false);
            return;
        }
        // The account's own: YouTube Music keeps the name and words, so every device shows them.
        busy.set(true);
        spawn(async move {
            let sent = renamed.is_some() || reworded.is_some();
            let done = tokio::task::spawn_blocking(move || {
                if sent {
                    let youtube = online.youtube()?;
                    youtube.describe_playlist(&now.id, renamed.as_deref(), reworded.as_deref())?;
                }
                own_library::set_look(&online, look);
                anyhow::Ok(())
            });
            let done = done.await;
            busy.set(false);
            match done {
                Ok(Ok(())) => {
                    open.set(false);
                    onsaved.call(sent);
                }
                _ => toasts.say(tr("Couldn’t change the playlist")),
            }
        });
    });
    let now = page();
    let note = if now.owned {
        tr("The name and description are saved to YouTube Music. The cover stays on this computer.")
    } else if now.id.starts_with(PLAYLIST) {
        tr("Kept on this computer.")
    } else {
        tr("Shown only on this computer. Leave a field empty to show the original.")
    };
    let picture = cover().or_else(|| now.thumbnail.clone().filter(|_| !removed()));
    let artworks = artworks(&now);
    rsx! {
        button {
            r#type: "button",
            class: CIRCLE,
            "aria-label": tr("Edit playlist"),
            title: tr("Edit playlist"),
            onclick: move |_| start.call(()),
            Icon { name: "Pencil", size: 17 }
        }
        if open() {
            Dialog {
                title: tr("Edit playlist"),
                description: note,
                onclose: move |()| open.set(false),
                actions: rsx! {
                    DialogButton { onclick: move |()| open.set(false), {tr("Cancel")} }
                    DialogButton {
                        primary: true,
                        disabled: busy(),
                        onclick: move |()| save.call(()),
                        {tr("Save")}
                    }
                },
                div { class: "flex items-center gap-4",
                    div { class: "w-24 shrink-0",
                        Art { src: picture, width: 96, missing: "Photo" }
                    }
                    div { class: "flex flex-col items-start gap-2",
                        button { r#type: "button", class: SMALL, onclick: choose, {tr("Choose cover")} }
                        if cover().is_some() {
                            button {
                                r#type: "button",
                                class: SMALL,
                                onclick: move |_| {
                                    cover.set(None);
                                    removed.set(true);
                                },
                                {tr("Remove cover")}
                            }
                        }
                    }
                }
                if !artworks.is_empty() {
                    div {
                        p { class: "mb-2 type-callout text-secondary", {tr("Or use a song’s artwork")} }
                        div { class: "flex flex-wrap gap-2 overflow-y-auto", style: "max-height: 128px",
                            for (title, src) in artworks {
                                button {
                                    key: "{src}",
                                    r#type: "button",
                                    class: if cover().as_ref() == Some(&src) { "w-12 rounded-md ring-2 ring-key" } else { "w-12 rounded-md" },
                                    "aria-label": "{title}",
                                    "aria-pressed": cover().as_ref() == Some(&src),
                                    title: "{title}",
                                    onclick: {
                                        let src = src.clone();
                                        move |_| {
                                            cover.set(Some(src.clone()));
                                            removed.set(false);
                                        }
                                    },
                                    Art { src: Some(src.clone()), width: 48 }
                                }
                            }
                        }
                    }
                }
                input {
                    class: FIELD,
                    "aria-label": tr("Playlist name"),
                    placeholder: tr("Playlist name"),
                    value: "{name}",
                    oninput: move |event| name.set(event.value()),
                }
                Suggestions {
                    options: studio::names(&name(), &heard(&now), &played()),
                    onpick: move |text| name.set(text),
                }
                textarea {
                    class: FIELD,
                    rows: "3",
                    "aria-label": tr("Description"),
                    placeholder: tr("Description"),
                    value: "{about}",
                    oninput: move |event| about.set(event.value()),
                }
                Suggestions {
                    options: studio::sentences(&about(), &heard(&now), &played()),
                    onpick: move |text| about.set(text),
                }
            }
        }
    }
}

fn heard(page: &ListPage) -> Vec<studio::Heard<'_>> {
    page.tracks
        .iter()
        .map(|t| {
            let by = t.artists.first().map_or("", |a| a.name.as_str());
            (t.title.as_str(), by)
        })
        .collect()
}

/// Each song picture once, with the song it is from: an album's songs share theirs.
fn artworks(page: &ListPage) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for track in &page.tracks {
        if let Some(src) = &track.thumbnail
            && (src.starts_with("https://") || src.starts_with("data:"))
            && !found.iter().any(|(_, known)| known == src)
        {
            found.push((track.title.clone(), src.clone()));
        }
    }
    found
}
