#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Ciel for desktop: start-up, and the window.

mod look;
mod models;
mod online;
mod pictures;
mod player;
mod screens;
mod sharpen;
mod shoot;
#[cfg(any(windows, target_os = "macos"))]
mod sign_in;
#[cfg(any(windows, target_os = "macos"))]
mod spotify_page;
mod text_model;
mod tour;

use std::{
    env,
    hash::{BuildHasher, RandomState},
};

use anyhow::{Context, Result};
use ciel_core::{
    identity::Identity,
    links,
    store::{Library, Store},
};
use ciel_platform::one_copy::{self, Copy};
use online::Online;
use slint::ComponentHandle;

slint::include_modules!();

fn main() {
    if let Err(problem) = run() {
        ciel_platform::show_problem(&format!("Ciel couldn’t open.\n\n{problem:#}"));
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let exe = env::current_exe()?;
    // The installer always puts a `resources` folder beside the program.
    let installed = exe.with_file_name("resources").is_dir();
    let identity = Identity::new(&args, installed);

    let waiting = match one_copy::open(&identity.app_id, &args)? {
        Copy::First(waiting) => waiting,
        Copy::Second => return Ok(()),
    };
    #[cfg(windows)]
    prepare_windows(&identity, &exe)?;

    let profile = identity.profile()?;
    let library = Library::open(&profile, identity.music())
        .context("neither the Music folder nor app data can be written to")?;
    let mut store = Store::open(&profile, &library)?;
    // Ciel 2's export, if 2.1.0 left one: a failure only means it is tried next time.
    let carried = ciel_core::migration::import(&profile, &mut store, &library.root)
        .inspect_err(|problem| eprintln!("migration: {problem:#}"))
        .ok()
        .flatten();
    let online = Online::new(&profile, store);
    models::find_in(&profile);

    // `--shoot <folder>`: the pages drawn off screen, for looking at the UI without its window.
    let shooter = match args.first().is_some_and(|arg| arg == "--shoot") {
        true => Some(shoot::install()?),
        false => {
            slint::BackendSelector::new()
                .renderer_name("skia".into())
                .select()?;
            None
        }
    };
    let app = App::new()?;
    look::join(&app, &online);
    pictures::join(&app);
    let (player, replay) = screens::join(
        &app,
        &online,
        ciel_core::downloads::Downloads::new(&library),
    )?;
    open_asked(&app, &args);
    tell_migration(&app, &online, &profile, carried);
    // Today's odds of asking for support when Ciel opens.
    let free = app.global::<Pages>().get_dialog().is_empty();
    if free && RandomState::new().hash_one(0).is_multiple_of(20) {
        app.global::<Pages>().set_dialog("support".into());
    }
    if args.iter().any(|arg| arg == "--tour") {
        app.global::<Pages>().set_dialog("".into());
        tour::start(&app);
    }

    if let Some(shooter) = &shooter {
        let folder = args
            .get(1)
            .map_or_else(|| profile.join("shots"), Into::into);
        shoot::run(shooter, &app, &folder)?;
        player.close();
        return Ok(());
    }

    let window = app.as_weak();
    waiting.listen(move |args| {
        let _ = window.upgrade_in_event_loop(move |app| {
            screens::come_forward(&app);
            open_asked(&app, &args);
        });
    });
    let window = app.as_weak();
    app.window()
        .on_close_requested(move || screens::closing(&window.unwrap()));
    let presence = online.presence();
    app.run()?;
    let _ = ciel_core::presence::ping(&presence, false);
    // Saves the place in the song, which the files below then hold.
    player.close();
    replay.finish();
    let session = online.save_session();
    online.store().save().and(session)
}

/// Says what came over from Ciel 2, or offers 2.1.0 once to someone who used 2.x without it.
fn tell_migration(
    app: &App,
    online: &Online,
    profile: &std::path::Path,
    carried: Option<ciel_core::migration::Carried>,
) {
    if let Some(carried) = carried {
        let said = format!(
            "Brought over from Ciel 2: {} settings, {} plays, {} songs",
            carried.settings, carried.sessions, carried.songs
        );
        return app.global::<Toast>().invoke_say(said.into());
    }
    let mut store = online.store();
    let exported = ciel_core::migration::export_file(profile).exists();
    if exported
        || !ciel_core::migration::used_two(profile)
        || store.settings.get("migrationOffered").is_some()
    {
        return;
    }
    store
        .settings
        .set("migrationOffered", serde_json::json!(true));
    app.global::<Pages>().set_dialog("migrate".into());
}

/// Opens the first argument that is one of Ciel's links, if any, and the mini player if
/// that is asked for.
fn open_asked(app: &App, args: &[String]) {
    if let Some(page) = args.iter().find_map(|arg| links::resolve(arg)) {
        app.global::<Pages>().invoke_open(page.into());
    }
    if args.iter().any(|arg| arg == "--mini-player") {
        screens::open_mini(app);
    }
}

#[cfg(windows)]
fn prepare_windows(identity: &Identity, exe: &std::path::Path) -> Result<()> {
    ciel_platform::windows::set_app_id(&identity.app_id)?;
    if !identity.is_preview() {
        ciel_platform::windows::open_ciel_links(exe)?;
    }
    Ok(())
}
