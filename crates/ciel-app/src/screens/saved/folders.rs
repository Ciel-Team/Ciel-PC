//! The downloads switches and the Local Music folders.

use super::*;

pub(super) fn save(screen: &Screen) {
    let app = screen.window.unwrap();
    let view = app.global::<View>();
    let mut store = screen.online.store();
    let mut saved = store.settings.get(SETTINGS).cloned().unwrap_or(json!({}));
    if let Some(saved) = saved.as_object_mut() {
        saved.insert("downloadLyrics".into(), json!(view.get_lyrics()));
        saved.insert("downloadAnimatedArt".into(), json!(view.get_art()));
    }
    store.settings.set(SETTINGS, saved);
    if let Err(problem) = store.settings.save() {
        eprintln!("downloads: {problem:#}");
    }
}

pub(super) fn add_folder(screen: &Screen) {
    #[cfg(windows)]
    {
        let screen = screen.clone();
        thread::spawn(move || {
            let picked = ciel_platform::folders::pick_folder("Add a folder to Local Music");
            let _ = screen
                .window
                .clone()
                .upgrade_in_event_loop(move |app| match picked {
                    Ok(Some(folder)) => {
                        let mut inner = screen.saved.lock();
                        if !inner.folders.contains(&folder) {
                            inner.folders.push(folder);
                        }
                        let folders = inner.folders.clone();
                        drop(inner);
                        keep_folders(&screen, &folders);
                    }
                    Ok(None) => {}
                    Err(problem) => tell(&app, Err(problem)),
                });
        });
    }
    #[cfg(not(windows))]
    tell(
        &screen.window.unwrap(),
        Err(anyhow::anyhow!(
            "Choosing folders only works on Windows so far."
        )),
    );
}

pub(super) fn keep_folders(screen: &Screen, folders: &[PathBuf]) {
    let app = screen.window.unwrap();
    show_folders(&app, folders);
    let names: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
    let mut store = screen.online.store();
    store.settings.set(LOCAL, json!({ "folders": names }));
    if let Err(problem) = store.settings.save() {
        eprintln!("local music: {problem:#}");
    }
}

pub(super) fn show_folders(app: &App, folders: &[PathBuf]) {
    let names = folders.iter().map(|f| f.display().to_string().into());
    app.global::<View>().set_folders(list(names));
}
