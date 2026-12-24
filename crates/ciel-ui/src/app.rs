//! The window: sidebar, page and the floating player.

use std::{rc::Rc, sync::Arc};

use ciel_core::lyrics::{Finder, Settings};
use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{fill, tr};
#[cfg(windows)]
use crate::player::{TASKBAR, Taskbar, TaskbarOn};
use crate::ui::christmas::Snow;
use crate::{
    account::Epoch,
    accounts::use_accounts,
    announce::use_announcements,
    app_icon::{self, AppIcon},
    chrome::Chrome,
    keys::{SearchBox, VolumeReveal, use_shortcuts},
    launch::{Invited, use_launches},
    load::Kept,
    look::{Look, Looks},
    media_keys::use_media_keys,
    nav::{Nav, Route},
    pages::Page,
    panel::{LyricsChoices, Panels, SidePanel},
    player::{
        FullScreen, Mini, MiniMode, MixDialog, MixOpen, PipelineDialog, PipelineOpen, PlayerBar,
        use_ai_check, use_video,
    },
    sidebar::Sidebar,
    spotify::use_spotify,
    state::{SavedChanged, SearchText, use_heard, use_runtime},
    tray::{TrayPopup, use_tray},
    ui::devices::use_phones,
    ui::downloading::use_downloading,
    ui::link::use_link,
    ui::{
        menu::{self, Menu, MenuHost},
        song_info::{SongInfo, SongInfoDialog},
        support::SupportPrompt,
        toast::{ToastHost, Toasts},
    },
    update::{UpdateDialog, Updates, use_update_checks},
    welcome::Welcome,
};

/// A name cut off with "…" shows in full while the pointer rests on it. Only tooltips
/// this adds are ever changed.
const FULL_NAME_ON_HOVER: &str = r"
document.addEventListener('mouseover', (event) => {
    const el = event.target;
    if (el.nodeType !== 1 || (el.title && !el.dataset.cielFull)) return;
    const style = getComputedStyle(el);
    const cut = (style.textOverflow === 'ellipsis' && el.scrollWidth > el.clientWidth)
        || (style.webkitLineClamp !== 'none' && el.scrollHeight > el.clientHeight);
    if (cut) {
        el.title = el.textContent.trim();
        el.dataset.cielFull = '1';
    } else if (el.dataset.cielFull) {
        el.removeAttribute('title');
        delete el.dataset.cielFull;
    }
});
";

#[component]
pub fn App() -> Element {
    let Shared {
        nav,
        menu,
        full,
        collapsed,
    } = use_shared();
    let shortcuts = use_shortcuts();
    let mut root = use_home_focus(nav, menu, full);
    let (welcomed, welcome) = use_welcome();
    if !welcomed() {
        return rsx! {
            Chrome {}
            Welcome { ondone: welcome }
            ToastHost {}
            Snow {}
            TrayPopup {}
        };
    }
    rsx! {
        div {
            class: "ciel-shell grid h-full grid-rows-[minmax(0,1fr)_auto]",
            "data-sidebar-collapsed": "{collapsed}",
            tabindex: "-1",
            onkeydown: move |event| shortcuts.call(event),
            onmounted: move |event| root.set(Some(event.data())),
            // Mouse back and forward buttons.
            onmouseup: move |event| {
                match event.trigger_button() {
                    Some(dioxus::html::input_data::MouseButton::Fourth) => nav.back(),
                    Some(dioxus::html::input_data::MouseButton::Fifth) => nav.forward(),
                    _ => {}
                }
            },
            Chrome {}
            Middle { collapsed }
            FullScreen {}
            Mini {}
            TrayPopup {}
            if cfg!(windows) {
                TaskbarPlayer {}
            }
            MenuHost {}
            SongInfoDialog {}
            PipelineDialog {}
            MixDialog {}
            UpdateDialog {}
            SupportPrompt {}
            ToastHost {}
            Snow {}
        }
    }
}

/// The sidebar, the page and the side panel, over the player bar.
#[component]
fn Middle(collapsed: Signal<bool>) -> Element {
    let runtime = use_runtime();
    let here = use_context::<Nav>().here();
    let Epoch(epoch) = use_context();
    rsx! {
        div { class: "relative min-h-0 overflow-hidden",
            div { class: "absolute inset-0 origin-center overflow-hidden bg-page [contain:strict]",
                Sidebar {
                    collapsed: collapsed(),
                    oncollapse: move |now| {
                        collapsed.set(now);
                        runtime.online().keep(COLLAPSED, Value::Bool(now));
                    },
                }
                // A new element per page, so each one starts scrolled to the top.
                for route in [here] {
                    main {
                        key: "{epoch}-{route.key()}",
                        id: "scrollable-page",
                        "data-desktop": "true",
                        tabindex: "-1",
                        class: MAIN,
                        div { class: "min-h-full pb-[calc(var(--player-pill-height)+var(--player-bottom-offset)+40px)]",
                            Page { route }
                        }
                    }
                }
                // Fades a page's tint out as it passes under the sidebar.
                div { class: FADE, "aria-hidden": "true" }
                SidePanel {}
            }
            PlayerBar {}
        }
    }
}

/// What the layout itself needs of the shared state.
struct Shared {
    nav: Nav,
    menu: Signal<Option<menu::Open>>,
    full: Signal<bool>,
    collapsed: Signal<bool>,
}

/// Sets up everything the window shares and starts the background tasks. Order matters:
/// later items read earlier ones.
fn use_shared() -> Shared {
    use_heard();
    use_media_keys();
    let runtime = use_runtime();
    let icon = use_signal(|| app_icon::chosen(runtime.online()));
    use_context_provider(move || AppIcon(icon));
    use_tray();
    let nav = use_context_provider({
        let nav = Nav::use_new(Route::Home);
        move || nav
    });
    let typed = use_signal(String::new);
    let asked = use_signal(String::new);
    use_context_provider(move || SearchText { typed, asked });
    use_context_provider(Kept::default);
    let epoch = use_signal(|| 0);
    use_context_provider(move || Epoch(epoch));
    // Caches lyrics so they show at once when returning to a song.
    use_context_provider(Arc::<Finder>::default);
    let choices = use_signal(|| Settings::read(&runtime.online().store().settings));
    use_context_provider(move || LyricsChoices(choices));
    let saved = use_signal(|| 0);
    use_context_provider(move || SavedChanged(saved));
    use_downloading();
    let side = use_signal(|| None);
    let full = use_signal(|| false);
    use_context_provider(move || Panels { side, full });
    let reveal = use_signal(|| 0_u32);
    use_context_provider(move || VolumeReveal(reveal));
    let menu = use_signal(|| None);
    let menu = use_context_provider(move || Menu(menu)).0;
    let toasts = Toasts::use_new();
    use_context_provider(move || toasts);
    use_hook(|| {
        if let Some(carried) = runtime.carried() {
            toasts.say(match (carried.sessions, carried.songs) {
                (0, 0) => tr("Brought your settings over from Ciel 2").to_owned(),
                (plays, songs) => fill(
                    "Brought over from Ciel 2: {plays} plays, {songs} songs",
                    &[("plays", &plays), ("songs", &songs)],
                ),
            });
        }
    });
    let about = use_signal(|| None);
    use_context_provider(move || SongInfo(about));
    use_video();
    use_ai_check();
    let mix = use_signal(|| false);
    use_context_provider(move || MixOpen(mix));
    let pipeline = use_signal(|| false);
    use_context_provider(move || PipelineOpen(pipeline));
    use_phones();
    use_link();
    use_spotify();
    use_accounts();
    let invited = use_signal(String::new);
    use_context_provider(move || Invited(invited));
    let open = use_signal(|| false);
    let at = use_signal(|| None);
    use_context_provider(move || MiniMode { open, at });
    #[cfg(windows)]
    use_taskbar();
    use_launches();
    use_announcements();
    use_hook(|| {
        document::eval(FULL_NAME_ON_HOVER);
    });
    let looks = use_signal(|| Look::read(runtime.online()));
    use_context_provider(move || Looks(looks));
    // The stylesheet reads the colours and theme from `<html>`.
    use_effect(move || {
        document::eval(&looks.read().script());
    });
    let collapsed = use_signal({
        let runtime = runtime.clone();
        move || {
            let store = runtime.online().store();
            store.settings.get(COLLAPSED).and_then(Value::as_bool) == Some(true)
        }
    });
    let offer = use_signal(|| None);
    use_context_provider(move || Updates(offer));
    use_update_checks();
    let box_ = use_signal(|| None);
    use_context_provider(move || SearchBox(box_));
    Shared {
        nav,
        menu,
        full,
        collapsed,
    }
}

/// Key presses only arrive while something has keyboard focus, so take focus back when
/// the page changes or a menu or the player closes. Returns a slot for the element that
/// gets focus.
fn use_home_focus(
    nav: Nav,
    menu: Signal<Option<menu::Open>>,
    full: Signal<bool>,
) -> Signal<Option<Rc<MountedData>>> {
    let root = use_signal(|| None::<Rc<MountedData>>);
    let mut was_full = use_hook(|| CopyValue::new(false));
    use_effect(move || {
        let searching = nav.here() == Route::Search;
        let covered = menu.read().is_some();
        let up = full();
        // Take focus back after the full-screen player closes.
        let left = was_full.replace(up) && !up;
        if let (false, false, Some(root)) = (searching && !left, covered || up, root()) {
            spawn(async move {
                let _ = root.set_focus(true).await;
            });
        }
    });
    root
}

/// Whether the welcome screen was seen, and how to mark it seen.
fn use_welcome() -> (Signal<bool>, Callback<()>) {
    let runtime = use_runtime();
    let mut welcomed = use_signal({
        let runtime = runtime.clone();
        move || {
            let store = runtime.online().store();
            store
                .settings
                .get("look")
                .is_some_and(|look| look["welcomed"] == true)
        }
    });
    let welcome = use_callback(move |()| {
        let saved = runtime.online().store().settings.get("look").cloned();
        let mut look = saved
            .filter(Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        look["welcomed"] = true.into();
        runtime.online().keep("look", look);
        welcomed.set(true);
    });
    (welcomed, welcome)
}

/// Taskbar media controls, on unless turned off in Settings.
#[cfg(windows)]
fn use_taskbar() {
    let runtime = use_runtime();
    let on = use_signal(|| runtime.online().desktop_switch(TASKBAR) != Some(false));
    use_context_provider(move || TaskbarOn(on));
}

#[component]
fn TaskbarPlayer() -> Element {
    #[cfg(windows)]
    return rsx! { Taskbar {} };
    #[cfg(not(windows))]
    rsx! {}
}

/// Uses version 2's setting name.
const COLLAPSED: &str = "sidebarCollapsed";

const MAIN: &str = "absolute inset-0 overflow-x-hidden overflow-y-auto overscroll-contain pl-(--web-navigation-width) will-change-[scroll-position] [contain:strict] [scrollbar-gutter:stable] data-tint:bg-(--page-tint) data-tint:transition-[background-color] data-tint:duration-300 data-tint:ease-in-out max-sm:pt-(--mobile-top-bar-height) max-sm:pl-0";

const FADE: &str = "pointer-events-none absolute inset-y-0 left-0 z-(--z-default) w-(--web-navigation-width) bg-[linear-gradient(90deg_in_oklab,var(--pageBG)_0%,var(--pageBG)_12%,color-mix(in_oklab,var(--pageBG)_99.0%,transparent)_17.5%,color-mix(in_oklab,var(--pageBG)_96.2%,transparent)_23.0%,color-mix(in_oklab,var(--pageBG)_91.6%,transparent)_28.5%,color-mix(in_oklab,var(--pageBG)_85.4%,transparent)_34.0%,color-mix(in_oklab,var(--pageBG)_77.8%,transparent)_39.5%,color-mix(in_oklab,var(--pageBG)_69.1%,transparent)_45.0%,color-mix(in_oklab,var(--pageBG)_59.8%,transparent)_50.5%,color-mix(in_oklab,var(--pageBG)_50.0%,transparent)_56.0%,color-mix(in_oklab,var(--pageBG)_40.2%,transparent)_61.5%,color-mix(in_oklab,var(--pageBG)_30.9%,transparent)_67.0%,color-mix(in_oklab,var(--pageBG)_22.2%,transparent)_72.5%,color-mix(in_oklab,var(--pageBG)_14.6%,transparent)_78.0%,color-mix(in_oklab,var(--pageBG)_8.4%,transparent)_83.5%,color-mix(in_oklab,var(--pageBG)_3.8%,transparent)_89.0%,color-mix(in_oklab,var(--pageBG)_1.0%,transparent)_94.5%,transparent_100%)] max-sm:hidden";
