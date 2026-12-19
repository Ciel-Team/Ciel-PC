# Ciel for desktop, in Rust and Slint

The new Ciel desktop app: same look, same features, same data, without a browser inside.
Today's app lives in [Ciel-Desktop](https://github.com/diimhaze/Ciel-Desktop) and stays there untouched.

**Where it stands:** Phase 2 of 9, YouTube Music and the player core. A bare test screen searches, plays, seeks, skips, fades and remembers your place. Ciel's own screens start in phase 3. Songs play signed out only, so age-restricted ones do not. Still to try: signing in to a real account. Still open: updating from the real 2.0.5.

| Folder | What it holds |
| --- | --- |
| `docs/plan.md` | The whole plan, phase by phase |
| `docs/trials.md` | What each trial proved |
| `crates/` | The app: what it knows, how it talks to the computer, and its screens |
| `tests/reference-screenshots/` | How every screen looks today, to compare with |
| `trials/` | The trials themselves, one folder each |

`cargo run -p ciel-app` opens the app with its own separate test data. `cargo xtask check` runs every check.

Licence: GPL-3.0, like Ciel-Desktop.
