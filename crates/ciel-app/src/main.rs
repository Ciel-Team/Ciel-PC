#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Ciel for desktop: start-up, and the window.

mod look;
mod online;
mod pictures;
mod player;
mod screens;
#[cfg(windows)]
mod sign_in;
#[cfg(windows)]
mod spotify_page;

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
use slint::{CloseRequestResponse, ComponentHandle, winit_030::WinitWindowAccessor};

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
    let online = Online::new(&profile, Store::open(&profile, &library)?);

    slint::BackendSelector::new()
        .renderer_name("skia".into())
        .select()?;
    let app = App::new()?;
    look::join(&app, &online);
    pictures::join(&app);
    let player = screens::join(
        &app,
        &online,
        ciel_core::downloads::Downloads::new(&library),
    )?;
    open_link(&app, &args);
    // Today's odds of asking for support when Ciel opens.
    if RandomState::new().hash_one(0).is_multiple_of(20) {
        app.global::<Pages>().set_dialog("support".into());
    }

    let window = app.as_weak();
    waiting.listen(move |args| {
        let _ = window.upgrade_in_event_loop(move |app| {
            open_link(&app, &args);
            come_forward(&app);
        });
    });
    // Even if the sign-in window is still open.
    app.window().on_close_requested(|| {
        let _ = slint::quit_event_loop();
        CloseRequestResponse::HideWindow
    });
    app.run()?;
    // Saves the place in the song, which the files below then hold.
    player.close();
    let session = online.save_session();
    online.store().save().and(session)
}

/// Opens the first argument that is one of Ciel's links, if any.
fn open_link(app: &App, args: &[String]) {
    if let Some(page) = args.iter().find_map(|arg| links::resolve(arg)) {
        app.global::<Pages>().invoke_open(page.into());
    }
}

fn come_forward(app: &App) {
    app.window().set_minimized(false);
    app.window()
        .with_winit_window(|window| window.focus_window());
}

#[cfg(windows)]
fn prepare_windows(identity: &Identity, exe: &std::path::Path) -> Result<()> {
    ciel_platform::windows::set_app_id(&identity.app_id)?;
    if !identity.is_preview() {
        ciel_platform::windows::open_ciel_links(exe)?;
    }
    Ok(())
}
