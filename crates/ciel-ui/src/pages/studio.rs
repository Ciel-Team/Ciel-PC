//! Playlist Studio: a description read into a brief, searched and ranked like the phone
//! does, then played or saved.

use std::collections::{HashMap, HashSet};

use ciel_core::{
    player::SourceKind,
    replay::Session,
    studio::{self, Brief, Draft, Taste},
};
use ciel_runtime::{own_library, text_model};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    nav::{Route, use_nav},
    pages::settings::kit::{PRIMARY_BUTTON, SECONDARY_BUTTON},
    state::use_runtime,
    ui::{dialog::FIELD, header::PageHeader, suggestions::Suggestions},
};

#[component]
pub fn Studio() -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let mut prompt = use_signal(String::new);
    // shortcut: the draft is lost on leaving the page; keep it in app state if that annoys.
    let mut brief = use_signal(|| None::<Brief>);
    let mut draft = use_signal(Vec::<Draft>::new);
    let mut left_out = use_signal(HashSet::<String>::new);
    let mut said = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let signed_in = runtime.online().cookies().is_some();

    let online = runtime.clone();
    let make = use_callback(move |()| {
        let Some(wanted) = brief.peek().clone() else {
            return;
        };
        if *busy.peek() {
            return;
        }
        busy.set(true);
        said.set(tr("Getting ready…").to_owned());
        let locked: Vec<Draft> = draft.peek().iter().filter(|d| d.locked).cloned().collect();
        let left = left_out.peek().clone();
        let runtime = online.clone();
        spawn(async move {
            let (progress, mut heard) = tokio::sync::mpsc::unbounded_channel();
            let count = wanted.count;
            let made = tokio::task::spawn_blocking(move || {
                text_model::fetch();
                let youtube = runtime.online().youtube()?;
                let taste = taste(runtime.replay().sessions());
                anyhow::Ok(studio::generate(
                    &youtube,
                    &wanted,
                    &taste,
                    Some(&text_model::closeness),
                    &locked,
                    &left,
                    &move |p: studio::Progress| {
                        let _ = progress.send(fill(
                            "Searched {searched} of {searches} · {found} songs found",
                            &[
                                ("searched", &p.searched),
                                ("searches", &p.searches),
                                ("found", &p.found),
                            ],
                        ));
                    },
                ))
            });
            while let Some(line) = heard.recv().await {
                said.set(line);
            }
            match made.await {
                Ok(Ok(songs)) => {
                    said.set(match songs.len() {
                        0 => tr("Nothing turned up. Try other words, a genre or an artist.")
                            .to_owned(),
                        n if n < count => fill(
                            "{count} fewer than asked: the searches ran out.",
                            &[("count", &(count - n))],
                        ),
                        _ => String::new(),
                    });
                    draft.set(songs);
                }
                Ok(Err(problem)) => said.set(format!("{problem:#}")),
                Err(problem) => said.set(problem.to_string()),
            }
            busy.set(false);
        });
    });
    let read = use_callback(move |()| {
        let text = prompt.peek().trim().to_owned();
        if !text.is_empty() && !*busy.peek() {
            brief.set(Some(studio::parse(&text)));
            draft.write().retain(|d| d.locked);
            make.call(());
        }
    });
    let title = move || {
        brief
            .peek()
            .as_ref()
            .map_or_else(|| tr("Studio").to_owned(), |b| b.title.clone())
    };
    let songs = move || {
        draft
            .peek()
            .iter()
            .map(|d| d.track.clone())
            .collect::<Vec<_>>()
    };
    let player = runtime.clone();
    let play = use_callback(move |at: usize| {
        let from = actions::source(&title(), SourceKind::Playlist, None);
        player.play_list(songs(), at, from);
    });
    let saver = runtime.clone();
    let save = use_callback(move |()| {
        if *busy.peek() {
            return;
        }
        if !signed_in {
            let page = own_library::new_playlist(saver.online(), &title(), songs());
            nav.go(Route::Playlist(page));
            return;
        }
        busy.set(true);
        let online = saver.online().clone();
        let ids: Vec<String> = songs().into_iter().map(|t| t.video_id).collect();
        let name = title();
        let about = brief.peek().as_ref().map(|b| b.prompt.clone());
        spawn(async move {
            let made = tokio::task::spawn_blocking(move || {
                online
                    .youtube()?
                    .create_playlist(&name, &about.unwrap_or_default(), &ids)
            });
            match made.await {
                Ok(Ok(id)) => nav.go(Route::Playlist(format!("VL{id}"))),
                Ok(Err(problem)) => said.set(format!("{problem:#}")),
                Err(problem) => said.set(problem.to_string()),
            }
            busy.set(false);
        });
    });
    let notes = brief().map(|b| b.notes.join(" ")).unwrap_or_default();
    rsx! {
        PageHeader { title: tr("Playlist Studio"), back: true }
        div { class: "mx-(--body-gutter) mt-4 mb-[120px] flex max-w-[720px] flex-col gap-3",
            p { class: "type-callout text-secondary",
                {tr("Describe a playlist. Ciel drafts it from your sources for you to edit.")}
            }
            button {
                r#type: "button",
                class: "{SECONDARY_BUTTON} self-start",
                onclick: move |_| nav.go(Route::YearByYear),
                "Year by Year"
            }
            div { class: "flex gap-2",
                input {
                    class: FIELD,
                    "aria-label": tr("Describe a playlist"),
                    placeholder: tr("40 songs for a rainy night drive, mellow R&B into UK garage"),
                    value: "{prompt}",
                    oninput: move |event| prompt.set(event.value()),
                    onkeydown: move |event| {
                        if event.key() == Key::Named(NamedKey::Enter) {
                            read.call(());
                        }
                    },
                }
                button {
                    r#type: "button",
                    class: PRIMARY_BUTTON,
                    disabled: busy() || prompt().trim().is_empty(),
                    onclick: move |_| read.call(()),
                    {tr("Make Playlist")}
                }
            }
            Suggestions {
                options: studio::sentences(&prompt(), &[], &[]),
                onpick: move |text| prompt.set(text),
            }
            if !notes.is_empty() {
                p { class: "type-callout text-secondary", "{notes}" }
            }
            if !said().is_empty() {
                p { class: "type-callout text-secondary", role: "status", "{said}" }
            }
            if !draft().is_empty() {
                div { class: "flex flex-wrap items-center gap-2",
                    span { class: "flex-1 type-title-3-emphasized", {fill("Songs: {len}", &[("len", &draft().len())])} }
                    button {
                        r#type: "button",
                        class: SECONDARY_BUTTON,
                        onclick: move |_| play.call(0),
                        {tr("Play")}
                    }
                    button {
                        r#type: "button",
                        class: SECONDARY_BUTTON,
                        disabled: busy(),
                        onclick: move |_| make.call(()),
                        {tr("Make Again")}
                    }
                    button {
                        r#type: "button",
                        class: SECONDARY_BUTTON,
                        disabled: busy(),
                        onclick: move |_| save.call(()),
                        {tr("Save")}
                    }
                }
                ul { class: "flex flex-col",
                    for (at, one) in draft().into_iter().enumerate() {
                        li {
                            key: "{one.track.video_id}",
                            class: "flex items-center gap-2 border-b border-quaternary py-2",
                            button {
                                r#type: "button",
                                class: "min-w-0 flex-1 cursor-pointer text-start",
                                onclick: move |_| play.call(at),
                                span { class: "block truncate type-body", "{one.track.title}" }
                                span { class: "block truncate type-callout text-secondary",
                                    "{one.track.artist_line()} · {one.reasons.join(\" · \")}"
                                }
                            }
                            button {
                                r#type: "button",
                                class: SECONDARY_BUTTON,
                                "aria-pressed": "{one.locked}",
                                onclick: move |_| {
                                    if let Some(d) = draft.write().get_mut(at) {
                                        d.locked = !d.locked;
                                    }
                                },
                                if one.locked { {tr("Kept")} } else { {tr("Keep")} }
                            }
                            button {
                                r#type: "button",
                                class: "cursor-pointer p-2 text-secondary",
                                "aria-label": fill("Remove {title}", &[("title", &one.track.title)]),
                                onclick: move |_| {
                                    let gone = draft.write().remove(at);
                                    left_out.write().insert(gone.track.video_id);
                                },
                                Icon { name: "Xmark", size: 16 }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// What Replay knows: the songs heard, and how much each artist is.
fn taste(sessions: Vec<Session>) -> Taste {
    let mut plays: HashMap<String, f32> = HashMap::new();
    for session in sessions.iter().filter(|s| s.counted) {
        let first = session.artist.split(',').next().unwrap_or_default();
        *plays.entry(studio::artist_key_of(first)).or_default() += 1.0;
    }
    let most = plays.values().copied().fold(1.0, f32::max);
    Taste {
        artists: plays.into_iter().map(|(a, n)| (a, n / most)).collect(),
        known: sessions.into_iter().map(|s| s.video_id).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taste_weighs_artists_by_counted_plays() {
        let play = |artist: &str, counted| Session {
            video_id: artist.to_owned(),
            artist: artist.to_owned(),
            counted,
            ..Session::default()
        };
        let taste = taste(vec![
            play("Ann, Bo", true),
            play("Ann", true),
            play("Cy", true),
            play("Di", false),
        ]);
        assert_eq!(taste.artists[&studio::artist_key_of("Ann")], 1.0);
        assert_eq!(taste.artists[&studio::artist_key_of("Cy")], 0.5);
        assert_eq!(taste.artists.len(), 2);
        assert_eq!(taste.known.len(), 4);
    }
}
