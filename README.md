# Ciel for desktop, in Rust and Slint

The new Ciel desktop app: same look, same features, same data, without a browser inside.
Today's app lives in [Ciel-Desktop](https://github.com/diimhaze/Ciel-Desktop) and stays there untouched.

**Where it stands:** Phase 4 of 9, the everyday pages, built and checked signed out; the signed-in parts wait for the owner. Every page of 2.0.5 is here except settings, downloads, local music and Replay: Home with Picked for you, full Search, Explore, Moods, Radio, Library, albums, playlists, artists, Watch, the full-screen player with music videos, and the song menu. Songs play signed out only, so age-restricted ones do not. Still to try: signing in to a real account, and updating from the real 2.0.5.

| Folder | What it holds |
| --- | --- |
| `docs/plan.md` | The whole plan, phase by phase |
| `docs/trials.md` | What each trial proved |
| `crates/` | The app: what it knows, how it talks to the computer, and its screens |
| `tests/reference-screenshots/` | How every screen looks today, to compare with |
| `trials/` | The trials themselves, one folder each |

`cargo run -p ciel-app` opens the app with its own separate test data. `cargo xtask check` runs every check.

Licence: GPL-3.0, like Ciel-Desktop.
