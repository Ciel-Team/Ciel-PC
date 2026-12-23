//! Radio page: stations from a song, recent stations, your mixes or a country's chart.

mod yours;

use std::time::Duration;

use ciel_core::{ai_music, choices, model::Track, youtube::Library};
use ciel_platform::locale;
use ciel_runtime::{
    feeds,
    radio::{self, Station},
};
use dioxus::prelude::*;

use crate::{
    icons::Icon,
    load::{Load, use_page},
    pages::Header,
    state::use_runtime,
    style,
    ui::{
        art::picture,
        search_bar::ScrollSearchBar,
        shelf::{SECTION, Scroller, ShelfRow, ShelfTitle},
        toast::use_toasts,
    },
};

use self::yours::Yours;
use crate::i18n::{fill, tr};

const NOTE: &str = "mx-(--body-gutter) text-secondary";

/// Counts stations started, so the recent ones are read again.
#[derive(Clone, Copy)]
struct Started(Signal<u32>);

/// Starts a station; the card shows loading until it plays.
fn use_station() -> (Signal<bool>, Callback<Station>) {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut changed = use_context::<Started>().0;
    let mut loading = use_signal(|| false);
    let start = use_callback(move |station: Station| {
        if *loading.peek() {
            return;
        }
        loading.set(true);
        let runtime = runtime.clone();
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || runtime.start_station(station)).await;
            if !matches!(done, Ok(Ok(()))) {
                toasts.say(tr("Couldn’t start this station"));
            }
            loading.set(false);
            *changed.write() += 1;
        });
    });
    (loading, start)
}

#[component]
pub fn Radio() -> Element {
    let changed = use_signal(|| 0);
    use_context_provider(move || Started(changed));
    let signed_in = use_runtime().online().cookies().is_some();
    let chosen = choices::feed_countries();
    let typed = use_signal(String::new);
    let countries = match chosen.is_empty() {
        true => vec![locale::country().map_or_else(|| "US".into(), |(code, _)| code)],
        false => chosen.clone(),
    };
    rsx! {
        Header { title: tr("Radio") }
        Find { typed, charts: !chosen.is_empty() }
        AddonRadio { typed }
        Recent { countries: chosen.clone() }
        Results { typed, countries: chosen.clone() }
        if signed_in && chosen.is_empty() {
            Yours {}
        }
        for country in countries {
            Chart { key: "{country}", country }
        }
    }
}

/// Stations from the add-ons, as on the phone; out of the way while searching.
#[component]
fn AddonRadio(typed: Signal<String>) -> Element {
    let runtime = use_runtime();
    let replay = runtime.replay().clone();
    let key = use_hook(|| feeds::addon_key(runtime.online(), "radio"));
    let (rows, _) = use_page(key, move |online| {
        anyhow::Ok(feeds::addon_radio(online, &replay))
    });
    let shelves = match rows {
        Load::Ready(rows) if typed.read().is_empty() => rows.to_vec(),
        _ => Vec::new(),
    };
    rsx! {
        for (place, shelf) in shelves.into_iter().enumerate() {
            ShelfRow { key: "{place}-{shelf.title}", shelf }
        }
    }
}

#[component]
fn Find(typed: Signal<String>, charts: bool) -> Element {
    let mut typed = typed;
    let placeholder = match charts {
        true => tr("Find a song in selected charts"),
        false => tr("Find a song to start a station"),
    };
    rsx! {
        ScrollSearchBar {
            form {
                role: "search",
                class: "relative flex w-full items-center",
                onsubmit: move |event| event.prevent_default(),
                Icon { name: "Magnifyingglass", size: 15, class: "pointer-events-none absolute left-2.5 text-secondary" }
                input {
                    r#type: "search",
                    value: "{typed}",
                    "aria-label": tr("Find a song for radio"),
                    placeholder,
                    class: "h-[38px] w-full min-w-0 border pt-1.5 pr-9 pb-[5px] pl-7 type-body text-primary placeholder:text-tertiary [&::-webkit-search-cancel-button]:hidden",
                    oninput: move |event| typed.set(event.value()),
                    onkeydown: move |event| {
                        if event.key() == Key::Named(NamedKey::Escape) {
                            typed.set(String::new());
                        }
                        crate::keys::stay(event);
                    },
                }
                if !typed().is_empty() {
                    button {
                        r#type: "button",
                        "aria-label": tr("Clear radio search"),
                        class: "ciel-radio-search-clear absolute right-2 grid size-6 place-items-center rounded-full text-secondary hover:text-primary",
                        onclick: move |_| typed.set(String::new()),
                        Icon { name: "Xmark", size: 13 }
                    }
                }
            }
        }
    }
}

/// Search results: from the chosen countries' charts, otherwise all of YouTube.
#[component]
fn Results(typed: Signal<String>, countries: ReadSignal<Vec<String>>) -> Element {
    let runtime = use_runtime();
    let found = use_resource(move || {
        let words = typed().trim().to_owned();
        let countries = countries();
        let online = runtime.online().clone();
        async move {
            if words.is_empty() {
                return None;
            }
            // Waits for the typing to pause.
            tokio::time::sleep(Duration::from_millis(300)).await;
            let asked = words.clone();
            let search = tokio::task::spawn_blocking(move || -> Option<Vec<Station>> {
                let youtube = online.youtube().ok()?;
                if countries.is_empty() {
                    let tracks = youtube.search_songs(&asked).ok()?;
                    return Some(tracks.into_iter().map(Station::song).collect());
                }
                let wanted = asked.to_lowercase();
                let mut stations = Vec::new();
                for country in &countries {
                    let charts = radio::charts(&youtube, country).ok()?;
                    let matching = charts.into_iter().filter(|chart| {
                        let named = format!("{} {}", chart.title, chart.artist);
                        named.to_lowercase().contains(&wanted)
                    });
                    stations.extend(matching.map(|chart| Station::chart(country, chart)));
                }
                Some(stations)
            });
            Some((words, search.await.ok().flatten()))
        }
    });
    if typed().trim().is_empty() {
        return rsx! {};
    }
    let found = found.read().clone().flatten();
    let title = fill("Results for “{words}”", &[("words", &typed().trim())]);
    rsx! {
        section { class: SECTION,
            ShelfTitle { title, to: None }
            match found {
                None => rsx! { p { class: NOTE, {tr("Searching…")} } },
                Some((_, None)) => rsx! { p { class: NOTE, {tr("Search failed.")} } },
                Some((_, Some(stations))) if stations.is_empty() => rsx! { p { class: NOTE, {tr("No songs found.")} } },
                Some((_, Some(stations))) => rsx! {
                    Scroller { kind: "square",
                        for station in stations {
                            li { key: "{station.id}",
                                StationCard { station }
                            }
                        }
                    }
                },
            }
        }
    }
}

#[component]
fn StationCard(station: Station, #[props(default)] recent: bool) -> Element {
    let (loading, start) = use_station();
    let label = fill("Start radio for {name}", &[("name", &station.title)]);
    let artwork = picture(station.artwork.as_deref(), None);
    let asked = station.clone();
    if recent {
        let artist = match station.artist.is_empty() {
            true => station.title.clone(),
            false => station.artist.clone(),
        };
        return rsx! {
            button {
                r#type: "button",
                disabled: loading(),
                "aria-label": "{label}",
                class: "group relative isolate aspect-square w-full overflow-hidden rounded-[16px] bg-quaternary text-white focus-visible:outline-2 focus-visible:outline-key disabled:opacity-70",
                onclick: move |_| start.call(asked.clone()),
                if let Some(artwork) = artwork {
                    img { src: "{artwork}", alt: "", loading: "lazy", draggable: "false", referrerpolicy: "no-referrer", class: "absolute inset-0 -z-10 size-full object-cover" }
                }
                span { class: "absolute inset-0 -z-10 bg-[linear-gradient(180deg,#0001_0%,#0005_45%,#000d_100%)]" }
                Icon { name: "DotRadiowavesLeftAndRight", size: 22, class: "absolute left-2.5 top-2.5" }
                Icon { name: "PlayFill", size: 22, class: "absolute right-2.5 top-2.5" }
                span { class: "absolute inset-x-3 bottom-3 flex flex-col text-left",
                    span { class: "line-clamp-2 type-callout-emphasized",
                        if loading() { {tr("Starting…")} } else { {fill("Radio for {artist}", &[("artist", &artist)])} }
                    }
                    span { class: "truncate type-caption text-white/75", "{station.title}" }
                }
            }
        };
    }
    rsx! {
        button {
            r#type: "button",
            disabled: loading(),
            "aria-label": "{label}",
            class: "group relative isolate aspect-square w-full overflow-hidden rounded-[12px] bg-quaternary text-white focus-visible:outline-2 focus-visible:outline-key disabled:opacity-70",
            onclick: move |_| start.call(asked.clone()),
            if let Some(artwork) = artwork {
                img { src: "{artwork}", alt: "", loading: "lazy", draggable: "false", referrerpolicy: "no-referrer", class: "absolute inset-0 -z-10 size-full scale-150 object-cover blur-[24px]" }
            }
            span { class: "absolute inset-0 -z-10 bg-black/20" }
            span { class: "absolute inset-x-0 top-0 bottom-6 grid place-items-center",
                img { src: "{*style::LOGO}", alt: "", draggable: "false", class: "w-[42%]" }
            }
            span { class: "absolute inset-x-2 bottom-2 truncate text-center type-callout-emphasized",
                if loading() { {tr("Starting…")} } else { "{station.title}" }
            }
        }
    }
}

#[component]
fn StationGrid(title: String, stations: Vec<Station>, #[props(default)] recent: bool) -> Element {
    if stations.is_empty() {
        return rsx! {};
    }
    let columns = match recent {
        true => "grid gap-3 px-(--body-gutter) grid-cols-2 lg:grid-cols-4",
        false => "grid gap-3 px-(--body-gutter) grid-cols-3 lg:grid-cols-6",
    };
    rsx! {
        section { class: SECTION, "aria-label": "{title}",
            ShelfTitle { title: title.clone(), to: None }
            div { class: columns,
                for station in stations {
                    StationCard { key: "{station.id}", station, recent }
                }
            }
        }
    }
}

/// Stations started before, then one song each from the artists heard lately.
#[component]
fn Recent(countries: ReadSignal<Vec<String>>) -> Element {
    let runtime = use_runtime();
    let changed = use_context::<Started>().0;
    let history = use_memo({
        let runtime = runtime.clone();
        move || {
            changed();
            let chosen = countries();
            let mut recent = radio::recent(runtime.online());
            if !chosen.is_empty() {
                recent.retain(|station| {
                    let country = station.id.strip_prefix("country:");
                    let country = country.and_then(|rest| rest.split(':').next());
                    country.is_some_and(|one| chosen.iter().any(|chosen| chosen == one))
                });
            }
            recent
        }
    });
    let seeds = use_resource(move || {
        let runtime = runtime.clone();
        let chosen = countries();
        async move {
            if !chosen.is_empty() {
                return Vec::new();
            }
            let read = tokio::task::spawn_blocking(move || {
                let mut heard: Vec<Track> = runtime.replay().this_month();
                let online = runtime.online();
                if online.cookies().is_some() {
                    let recent = online.youtube().and_then(|y| y.library(Library::Recent));
                    heard.extend(recent.map(|page| page.data.tracks).unwrap_or_default());
                }
                radio::seeds(heard)
            });
            read.await.unwrap_or_default()
        }
    });
    let shown = history();
    let fresh: Vec<Station> = seeds()
        .unwrap_or_default()
        .into_iter()
        .map(Station::song)
        .filter(|seed| !shown.iter().any(|station| station.id == seed.id))
        .collect();
    rsx! {
        StationGrid { title: tr("Recent stations"), stations: shown, recent: true }
        StationGrid { title: tr("From your listening history"), stations: fresh, recent: true }
    }
}

/// The stations made from one country's top songs.
#[component]
fn Chart(country: String) -> Element {
    let code = country.clone();
    let (charts, again) = use_page(format!("radio chart {country}"), move |online| {
        radio::charts(&online.youtube()?, &code)
    });
    let name = choices::countries()
        .find(|(code, _)| *code == country)
        .map_or(country.as_str(), |(_, name)| name);
    let title = fill("Stations · {name}", &[("name", &name)]);
    match charts {
        Load::Waiting => rsx! {},
        Load::Failed(_) => rsx! {
            p { class: "mt-4 {NOTE}",
                {fill("{name} stations unavailable. ", &[("name", &name)])}
                button { class: "text-key", onclick: move |_| again.call(()), {tr("Retry")} }
            }
        },
        Load::Ready(charts) => {
            let stations: Vec<Station> = charts
                .iter()
                .filter(|chart| !ai_music::hidden("", &chart.title, &chart.artist, &[], "", false))
                .cloned()
                .map(|chart| Station::chart(&country, chart))
                .collect();
            rsx! { StationGrid { title, stations } }
        }
    }
}
