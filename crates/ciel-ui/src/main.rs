#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Ciel desktop, built with Dioxus: startup and the window.

mod accent_art;
mod account;
mod actions;
mod announce;
mod app;
mod app_icon;
mod chrome;
mod fresh;
mod i18n;
mod ico;
mod icons;
mod keys;
mod launch;
mod load;
mod look;
mod media_keys;
mod nav;
mod pages;
mod panel;
mod player;
mod sidebar;
mod sign_in;
mod spotify;
mod state;
mod style;
mod tray;
mod ui;
mod update;
mod web_player;
mod welcome;

use std::{env, sync::Arc};

use anyhow::Result;
use ciel_core::identity::Identity;
use ciel_platform::one_copy::{self, Copy};
use ciel_runtime::{Runtime, player::local};
use dioxus::desktop::{Config, LogicalSize, WindowBuilder, icon_from_memory, tao::event::Event};
use tokio::sync::watch;

/// Minimum window size, except for the mini player.
pub const SMALLEST: LogicalSize<f64> = LogicalSize {
    width: 760.0,
    height: 560.0,
};

fn main() {
    if let Err(problem) = run() {
        ciel_platform::show_problem(&format!("Ciel couldn’t open.\n\n{problem:#}"));
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    // The sign-in window is another Ciel process, not the main one that plays music.
    if let [flag, folder, ..] = args.as_slice()
        && (flag == sign_in::FLAG || flag == sign_in::SPOTIFY_FLAG)
    {
        return sign_in::show(folder.into(), flag == sign_in::SPOTIFY_FLAG);
    }
    let exe = env::current_exe()?;
    let identity = Identity::new(&args, Identity::installed(&exe));

    fresh::wipe_if_asked(&identity)?;
    let waiting = match one_copy::open(&identity.app_id, &args)? {
        Copy::First(waiting) => waiting,
        Copy::Second => return Ok(()),
    };
    #[cfg(windows)]
    prepare_windows(&identity, &exe)?;

    let profile = identity.profile()?;
    let runtime = Arc::new(Runtime::open(&profile, identity.music())?);
    let files = local::sound_files(&args);
    if !files.is_empty() {
        runtime.play_files(&files);
    }

    // Counts this app with phone and web users; nothing about the user is sent.
    let presence = (!identity.is_preview()).then(|| runtime.online().presence());

    // Receive the arguments of any second copy.
    let (tell, asked) = watch::channel(args);
    waiting.listen(move |args| {
        tell.send_replace(args);
    });

    let closing = runtime.clone();
    let page = page(&look::Look::read(runtime.online()));
    let config = Config::new()
        .with_custom_index(page)
        .with_root_name("root")
        .with_window(window())
        // The built-in drop handler would take over the drags that reorder the queue.
        .with_disable_drag_drop_handler(true)
        .with_background_color((0, 0, 0, 255))
        .with_icon(icon_from_memory(include_bytes!(
            "../assets/brand/snow.png"
        ))?)
        .with_menu(None)
        // It would show every window, the hidden ones too; the tray does its own.
        .with_tray_icon_show_window_on_click(false)
        .with_data_directory(profile.join("webview"))
        .with_custom_event_handler(move |event, _| {
            // The event loop exits without dropping anything, so save here.
            if matches!(event, Event::LoopDestroyed) {
                if let Some(id) = &presence {
                    let _ = ciel_core::presence::ping(id, false);
                }
                closing.close();
            }
        });
    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .with_context(runtime)
        .with_context(asked)
        .launch(app::App);
    Ok(())
}

/// The HTML shell, already in the chosen colours when first shown.
fn page(look: &look::Look) -> String {
    format!(
        "<!DOCTYPE html><html {}><head><meta charset=\"utf-8\">\
         <meta name=\"color-scheme\" content=\"light dark\"><title>Ciel</title>\
         <style>{}</style><script>{}</script><script>{}</script><script>{}</script><script>{}</script><script>{}</script><script>{}</script><script>{}</script><script>{}</script><script>{}</script></head>\
         <body><div id=\"root\"></div></body></html>",
        i18n::page_language(),
        style::sheet(),
        look.script(),
        ui::shelf::SCRIPT,
        ui::popover::SCRIPT,
        icons::SCRIPT,
        ui::search_bar::SCRIPT,
        ui::ribbon::SCRIPT,
        ui::capture::SCRIPT,
        ui::pill_scroll::SCRIPT,
        player::SCRIPT
    )
}

/// Same size as version 2's window, without the system title bar.
fn window() -> WindowBuilder {
    let window = WindowBuilder::new()
        .with_title("Ciel")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(SMALLEST);
    #[cfg(target_os = "macos")]
    {
        use dioxus::desktop::tao::{dpi::LogicalPosition, platform::macos::WindowBuilderExtMacOS};
        window
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
            .with_title_hidden(true)
            .with_traffic_light_inset(LogicalPosition::new(18.0, 18.0))
    }
    #[cfg(not(target_os = "macos"))]
    window.with_decorations(false)
}

#[cfg(windows)]
fn prepare_windows(identity: &Identity, exe: &std::path::Path) -> Result<()> {
    ciel_platform::windows::set_app_id(&identity.app_id)?;
    if !identity.is_preview() {
        ciel_platform::windows::open_ciel_links(exe)?;
    }
    Ok(())
}
