//! The floating player bar, the full-screen player and the mini player.

mod ai_check;
mod badge;
mod buttons;
mod full;
mod lcd;
mod mini;
mod mix;
mod pill;
mod pipeline;
mod sheen;
#[cfg(windows)]
mod taskbar;
mod video;

use std::path::Path;

use dioxus::desktop::{WindowBuilder, WindowConfig};

pub use ai_check::use_ai_check;
pub use buttons::{FADING, toggle_like, use_liked};
pub use full::{FullScreen, SCRIPT};
pub use lcd::use_art;
pub use mini::{Mini, MiniMode};
pub use mix::{MixDialog, MixOpen};
pub use pill::PlayerBar;
pub use pipeline::{PipelineDialog, PipelineOpen};
#[cfg(windows)]
pub use taskbar::{TASKBAR, Taskbar, TaskbarOn};
pub use video::use_video;

/// A small transparent window without menus, showing `page`.
pub(crate) fn small_window(frame: WindowBuilder, page: String, profile: &Path) -> WindowConfig {
    WindowConfig::new()
        .with_window(frame)
        .with_custom_index(page)
        .with_root_name("root")
        .with_background_color((0, 0, 0, 0))
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_data_directory(profile.join("webview"))
}
