//! First-launch welcome, in Android's order: welcome, YouTube (skipped if signed in),
//! "Make Ciel yours", artists.

mod artists;
mod steps;

use dioxus::{
    desktop::{tao::window::Theme, window},
    prelude::*,
};

use crate::{
    app_icon, icons::Icon, look::Looks, pages::settings::credit::Makers, state::use_runtime,
    ui::ribbon,
};

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Welcome,
    Connect,
    Taste,
    Artists,
}

#[component]
pub fn Welcome(ondone: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let look = use_context::<Looks>().0.read().clone();
    let steps = use_hook(|| {
        let mut steps = vec![Step::Welcome, Step::Connect, Step::Taste, Step::Artists];
        if runtime.online().cookies().is_some() {
            steps.remove(1);
        }
        steps
    });
    let mut at = use_signal(|| 0_usize);
    let back = move |()| {
        let now = *at.peek();
        at.set(now.saturating_sub(1));
    };
    let last = steps.len() - 1;
    let mut next = move |()| {
        let now = *at.peek();
        at.set((now + 1).min(last));
    };
    // Look up artists while the welcome is being read.
    let wanted = use_signal(|| artists::START);
    let pool = artists::use_pool(wanted);
    let dark = match look.theme.as_str() {
        "light" => false,
        "dark" => true,
        _ => window().window.theme() != Theme::Light,
    };
    let logo = app_icon::picture(match dark {
        true => "white-transparent",
        false => "black-transparent",
    });
    let tint = ribbon::tint(&look.accent);
    rsx! {
        main { class: "ciel-welcome",
            div { "aria-hidden": "true", class: "pointer-events-none overflow-hidden bg-[#02040a] absolute inset-0", "data-ribbon": "{tint}" }
            div { class: "ciel-welcome-scrim" }
            div { class: "ciel-welcome-top",
                img { src: logo, width: "34", height: "34", alt: "", draggable: "false" }
                span { "Ciel" }
            }
            match steps[at()] {
                Step::Connect => rsx! { steps::Connect { onback: back, onnext: next } },
                Step::Taste => rsx! { steps::Taste { onback: back, onnext: next } },
                Step::Artists => rsx! {
                    artists::Artists { pool, wanted, onback: back, ondone }
                },
                Step::Welcome => rsx! {
                    section { class: "ciel-welcome-content", "aria-labelledby": "welcome-title",
                        div { class: "ciel-welcome-mark",
                            img { src: logo, width: "80", height: "80", alt: "", draggable: "false" }
                        }
                        div { class: "ciel-welcome-kicker",
                            Icon { name: "Waveform", size: 15 }
                            " YOUR MUSIC SPACE"
                        }
                        h1 { id: "welcome-title", "Welcome to Ciel." }
                        p { "Your music, in one place. Discover, play and make the experience your own." }
                        button { class: "ciel-enter", r#type: "button", onclick: move |_| next(()),
                            "Enter Ciel "
                            Icon { name: "ArrowRight", size: 19 }
                        }
                    }
                },
            }
            div { class: "ciel-welcome-footer", Makers {} }
        }
    }
}

/// The back button each later step has.
#[component]
fn Back(onback: EventHandler<()>) -> Element {
    rsx! {
        button { r#type: "button", class: "ciel-artists-back", "aria-label": "Back",
            onclick: move |_| onback.call(()),
            Icon { name: "ChevronLeft", size: 20 }
        }
    }
}
