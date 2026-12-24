//! The glass sidebar.

use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    account::AccountButton,
    icons::Icon,
    nav::{Route, use_nav},
    state::use_runtime,
    style,
    ui::{christmas, toast::use_toasts},
    update::{Stage, Updates},
};

const MAC: bool = cfg!(target_os = "macos");

const NAV: &str = "glass-pill ciel-glass-sidebar ciel-sidebar absolute inset-y-0 left-0 z-(--z-web-chrome) flex w-(--web-navigation-width) flex-col overflow-hidden rounded-none shadow-none! [contain:layout_style] after:shadow-[inset_-1px_0_0_var(--glassMaterialInnerStroke)]! max-sm:w-[min(280px,100vw)] max-sm:-translate-x-full max-sm:transition-transform max-sm:duration-(--duration-panel) max-sm:ease-panel max-sm:will-change-transform max-sm:data-[open=true]:translate-none";

const ITEM: &str = "ciel-nav-item group flex h-10 items-center gap-3 mb-0.5 px-2.5 py-1 rounded-[11px] type-body-reduced text-primary transition-[background-color] duration-150 hover:bg-quinary aria-[current=page]:bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)] cursor-pointer";

const ICON: &str = "inline-grid size-6 flex-none place-items-center transition-colors duration-200 [color:var(--artist-icon,var(--systemPrimary))]";

const LABEL: &str = "sidebar-label min-w-0 truncate";

const LIST: &str = "relative z-1 min-h-0 flex-1 overflow-y-auto overscroll-contain px-3 py-1 [mask-image:linear-gradient(180deg,transparent_0%,#000_10px,#000_calc(100%-12px),transparent_100%)] [scrollbar-width:none]";

#[component]
pub fn Sidebar(collapsed: bool, oncollapse: EventHandler<bool>) -> Element {
    let nav = use_nav();
    let here = nav.here();
    let runtime = use_runtime();
    let toasts = use_toasts();
    // On Home the mark has nowhere to go, so in season it plays Christmas music.
    let carols = here == Route::Home && christmas::is_on();
    let brand = if carols {
        tr("Play Christmas music")
    } else {
        tr("Ciel, Home")
    };
    let toggle = if collapsed {
        tr("Expand sidebar")
    } else {
        tr("Collapse sidebar")
    };
    rsx! {
        nav {
            id: "ciel-sidebar",
            tabindex: "-1",
            class: NAV,
            "data-open": "false",
            "data-collapsed": "{collapsed}",
            "aria-label": tr("Main"),
            if MAC {
                // macOS draws its own window buttons over this strip.
                div { class: "relative z-1 h-10 flex-none", "aria-hidden": "true" }
            }
            div { class: "sidebar-heading relative z-1 flex items-center justify-between px-4.5 {heading_height()}",
                a {
                    class: "sidebar-brand inline-flex items-center gap-2 rounded-[6px] cursor-pointer",
                    "aria-label": brand,
                    title: carols.then_some(brand),
                    tabindex: "0",
                    onclick: move |_| {
                        if carols {
                            spawn(christmas::play(runtime.clone(), toasts));
                        } else {
                            nav.go(Route::Home);
                        }
                    },
                    img {
                        src: "{*style::LOGO}",
                        width: "22",
                        height: "22",
                        alt: "",
                        "aria-hidden": "true",
                        draggable: "false",
                        class: "ciel-logo",
                        style: "display: inline-block; flex-shrink: 0; object-fit: contain;",
                    }
                    span { class: "sidebar-label type-[700_19px/24px] tracking-[-0.01em]", "Ciel" }
                }
            }
            div { class: LIST,
                ul { class: "flex flex-col",
                    for (to, label, symbol) in Route::SIDEBAR.map(|(to, label, symbol)| (to, tr(label), symbol)) {
                        li { key: "{label}",
                            a {
                                class: ITEM,
                                "aria-label": label,
                                title: label,
                                // A library section is still the library.
                                "aria-current": (here == to || (to == Route::Library && matches!(here, Route::Section(_))))
                                    .then_some("page"),
                                tabindex: "0",
                                onclick: {
                                    let (to, here) = (to.clone(), here.clone());
                                    move |_| match here == to {
                                        true => to_top(&to),
                                        false => nav.go(to.clone()),
                                    }
                                },
                                onkeydown: move |event| {
                                    if event.key() == Key::Named(NamedKey::Enter) {
                                        nav.go(to.clone());
                                    }
                                },
                                Icon { name: symbol, size: 24, class: ICON }
                                span { class: LABEL, "{label}" }
                            }
                        }
                    }
                }
            }
            div { class: "relative z-1 flex flex-col gap-2 px-3 pt-2.5 pb-4",
                SoftwareUpdate {}
                button {
                    r#type: "button",
                    class: "sidebar-collapse-toggle {ITEM} w-full text-left max-sm:hidden",
                    "aria-label": toggle,
                    title: toggle,
                    "aria-expanded": "{!collapsed}",
                    onclick: move |_| oncollapse.call(!collapsed),
                    span { class: "{ICON} ciel-sidebar-symbol", "aria-hidden": "true",
                        Icon { name: "SidebarLeft", size: 24, visible: collapsed }
                        Icon { name: "SidebarLeft", size: 24, visible: !collapsed }
                    }
                    span { class: LABEL, "{toggle}" }
                }
                AccountButton {}
            }
        }
    }
}

fn heading_height() -> &'static str {
    if MAC { "h-12" } else { "mt-1 h-15" }
}

/// Offered here once a newer release is out.
#[component]
fn SoftwareUpdate() -> Element {
    let updates = use_context::<Updates>();
    let _ = use_runtime();
    let Some(offer) = (updates.0)() else {
        return rsx! {};
    };
    if !ciel_core::updates::is_newer(&offer.update.version, crate::update::CURRENT) {
        return rsx! {};
    }
    let label = match offer.stage {
        Stage::Ready(_) => tr("Install Update"),
        Stage::Downloading(..) => tr("Downloading…"),
        _ => tr("Software Update"),
    };
    let version = offer.update.version;
    rsx! {
        button {
            r#type: "button",
            class: "{ITEM} w-full text-left",
            "aria-label": tr("Software Update"),
            title: tr("Software Update"),
            onclick: move |_| {
                let mut kept = updates.0;
                if let Some(offer) = kept.write().as_mut() {
                    offer.shown = true;
                }
            },
            span { class: ICON,
                Icon { name: "ArrowDownCircle", size: 18 }
            }
            span { class: LABEL, "{label}" }
            span {
                class: "sidebar-badge ml-auto shrink-0 rounded-[10px] bg-key-bg px-[7px] py-0.5 type-subhead-emphasized text-white",
                title: fill("Ciel {version} is available", &[("version", &version)]),
                "{version}"
            }
        }
    }
}

/// Clicking the current page again scrolls to the top and focuses search.
fn to_top(route: &Route) {
    let field = match route {
        Route::Search => "document.querySelector('main input[type=\"search\"]')?.focus();",
        _ => "",
    };
    document::eval(&format!(
        "document.getElementById('scrollable-page')?.scrollTo({{ top: 0 }}); {field}"
    ));
}
