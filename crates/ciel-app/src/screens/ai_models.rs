//! Settings, AI Models: each of `models::MODELS`, fetched or removed when asked.

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
};

use slint::{ComponentHandle, Weak};

use super::{Screen, list};
use crate::{
    AiModels, App, ModelRow,
    models::{self, MODELS},
};

/// What is happening to one model right now.
#[derive(Clone, Default)]
enum Doing {
    #[default]
    Nothing,
    Fetching(f32),
    Failed(String),
}

#[derive(Clone)]
struct Models {
    window: Weak<App>,
    folder: PathBuf,
    doing: Arc<Mutex<Vec<Doing>>>,
    cancels: Arc<Vec<Arc<AtomicBool>>>,
}

pub(super) fn join(app: &App, screen: &Screen) {
    let models = Models {
        window: app.as_weak(),
        folder: models::folder(screen.online.profile()),
        doing: Arc::new(Mutex::new(vec![Doing::Nothing; MODELS.len()])),
        cancels: Arc::new(MODELS.iter().map(|_| Arc::default()).collect()),
    };
    let view = app.global::<AiModels>();
    let on = models.clone();
    view.on_fetch(move |at| on.fetch(at as usize));
    let on = models.clone();
    view.on_cancel(move |at| on.cancels[at as usize].store(true, Relaxed));
    let on = models.clone();
    view.on_remove(move |at| on.remove(at as usize));
    // shortcut: checking every kept file's sum reads about 90 MB once at start; keep a note of checked sizes if that shows.
    let on = models.clone();
    thread::spawn(move || on.show());
}

impl Models {
    fn set(&self, at: usize, doing: Doing) {
        self.doing.lock().unwrap_or_else(PoisonError::into_inner)[at] = doing;
        self.show();
    }

    /// Reads the folder away from the window, then shows every model.
    fn show(&self) {
        let doing = self
            .doing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let rows: Vec<ModelRow> = MODELS
            .iter()
            .zip(doing)
            .map(|(model, doing)| {
                let size: u64 = model.files.iter().map(|file| file.size).sum();
                let ready = model
                    .files
                    .iter()
                    .all(|file| models::is_kept(&self.folder, file));
                let (state, progress, problem) = match doing {
                    Doing::Fetching(progress) => ("fetching", progress, String::new()),
                    Doing::Failed(problem) => ("failed", 0.0, problem),
                    Doing::Nothing if ready => ("ready", 1.0, String::new()),
                    Doing::Nothing => ("missing", 0.0, String::new()),
                };
                ModelRow {
                    title: model.title.into(),
                    purpose: model.purpose.into(),
                    about: format!("{} · {:.1} MB", model.license, size as f64 / 1e6).into(),
                    state: state.into(),
                    progress,
                    problem: problem.into(),
                }
            })
            .collect();
        let _ = self.window.upgrade_in_event_loop(move |app| {
            app.global::<AiModels>().set_models(list(rows));
        });
    }

    fn fetch(&self, at: usize) {
        if matches!(
            self.doing.lock().unwrap_or_else(PoisonError::into_inner)[at],
            Doing::Fetching(_)
        ) {
            return;
        }
        self.cancels[at].store(false, Relaxed);
        self.set(at, Doing::Fetching(0.0));
        let models = self.clone();
        thread::spawn(move || {
            let files = MODELS[at].files;
            let total: u64 = files.iter().map(|file| file.size).sum();
            let mut before = 0;
            for file in files {
                if !models::is_kept(&models.folder, file) {
                    let mut shown = 0.0;
                    let fetched =
                        models::fetch(&models.folder, file, &models.cancels[at], |part| {
                            let progress =
                                ((before as f64 + part * file.size as f64) / total as f64) as f32;
                            // A step each percent is plenty, and keeps the window calm.
                            if progress - shown >= 0.01 {
                                shown = progress;
                                models.set(at, Doing::Fetching(progress));
                            }
                        });
                    if let Err(problem) = fetched {
                        let cancelled = models.cancels[at].load(Relaxed);
                        let doing = match cancelled {
                            true => Doing::Nothing,
                            false => Doing::Failed(format!("Couldn’t download it: {problem}")),
                        };
                        return models.set(at, doing);
                    }
                }
                before += file.size;
            }
            models.set(at, Doing::Nothing);
        });
    }

    fn remove(&self, at: usize) {
        for file in MODELS[at].files {
            let _ = fs::remove_file(self.folder.join(file.name));
        }
        let models = self.clone();
        thread::spawn(move || models.set(at, Doing::Nothing));
    }
}
