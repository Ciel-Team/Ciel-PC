//! Account › Reset Music Taste, as on the phone: Ciel forgets the welcome's artists, and a
//! signed-in person's YouTube Music watch history is wiped, so both start fresh.

use ciel_core::youtube::Library;
use serde_json::json;
use slint::ComponentHandle;

use super::Screen;
use crate::{Account, App, Preferences};

/// History pages wiped at most; YouTube hands out about a hundred songs a page.
const MOST_PAGES: usize = 50;

pub(super) fn join(app: &App, screen: &Screen) {
    let on = screen.clone();
    app.global::<Preferences>().on_reset_taste(move || {
        let app = on.window.unwrap();
        on.online.keep(super::starter::KEY, json!([]));
        if !app.global::<Account>().get_signed_in() {
            app.global::<Preferences>()
                .set_taste_state("Your music taste is reset.".into());
            return;
        }
        app.global::<Preferences>().set_taste_state("running".into());
        on.ask(
            |youtube| {
                let mut wiped = 0;
                for _ in 0..MOST_PAGES {
                    let page = youtube.library(Library::Recent)?;
                    let tokens: Vec<String> = page
                        .data
                        .tracks
                        .into_iter()
                        .filter_map(|track| track.history_token)
                        .collect();
                    if tokens.is_empty() {
                        break;
                    }
                    for token in tokens {
                        youtube.remove_from_history(&token)?;
                        wiped += 1;
                    }
                }
                anyhow::Ok(wiped)
            },
            |app, wiped| {
                let said = match wiped {
                    Ok(wiped) => format!("Your music taste is reset. {wiped} songs left your YouTube history."),
                    Err(problem) => {
                        eprintln!("reset taste: {problem:#}");
                        "Ciel forgot your taste, but your YouTube history wasn't wiped. Check you're online and try again.".to_owned()
                    }
                };
                app.global::<Preferences>().set_taste_state(said.into());
            },
        );
    });
}
