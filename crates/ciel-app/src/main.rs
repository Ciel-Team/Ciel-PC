#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Ciel for desktop: start-up, and the window.

use std::{env, path::Path};

use anyhow::{Context, Result};
use ciel_core::{
    identity::Identity,
    links,
    store::{Library, Store},
};
use ciel_platform::one_copy::{self, Copy};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};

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

    slint::BackendSelector::new()
        .renderer_name("skia".into())
        .select()?;
    let app = App::new()?;
    open_link(&app, &args);

    let window = app.as_weak();
    waiting.listen(move |args| {
        let _ = window.upgrade_in_event_loop(move |app| {
            open_link(&app, &args);
            come_forward(&app);
        });
    });
    app.run()?;
    store.save()
}

/// Opens the first argument that is one of Ciel's links, if any.
fn open_link(app: &App, args: &[String]) {
    if let Some(page) = args.iter().find_map(|arg| links::resolve(arg)) {
        app.set_page(page.into());
    }
}

fn come_forward(app: &App) {
    app.window().set_minimized(false);
    app.window()
        .with_winit_window(|window| window.focus_window());
}

#[cfg(windows)]
fn prepare_windows(identity: &Identity, exe: &Path) -> Result<()> {
    ciel_platform::windows::set_app_id(&identity.app_id)?;
    if !identity.is_preview() {
        ciel_platform::windows::open_ciel_links(exe)?;
    }
    Ok(())
}
