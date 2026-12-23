//! Recent events for each song, for "Copy log", like the phone app.

use std::{
    collections::VecDeque,
    fmt::Display,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

/// The newest lines, of every song together.
const KEPT: usize = 500;

static SINCE: LazyLock<Instant> = LazyLock::new(Instant::now);
static LINES: Mutex<VecDeque<(String, String)>> = Mutex::new(VecDeque::new());

fn lines() -> MutexGuard<'static, VecDeque<(String, String)>> {
    LINES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `level` is `I` for information or `E` for an error. Never pass a URL or a key.
pub(super) fn note(id: &str, level: char, message: impl Display) {
    let line = format!("+{:.3}s {level} {message}", SINCE.elapsed().as_secs_f64());
    let mut lines = lines();
    if lines.len() == KEPT {
        lines.pop_front();
    }
    lines.push_back((id.to_owned(), line));
}

/// A song's lines, the oldest first.
pub fn of(id: &str) -> Vec<String> {
    let lines = lines();
    let about = lines.iter().filter(|(one, _)| one == id);
    about.map(|(_, line)| line.clone()).collect()
}
