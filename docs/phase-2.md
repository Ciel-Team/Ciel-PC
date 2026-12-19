# Phase 2 task list

YouTube Music and the player core. Each task ends with its own check.

- [x] **Read the pages.** `ciel-core/src/youtube/` turns YouTube Music's replies into songs, albums, artists, playlists and shelves. *Check:* the 12 catalogue replies in `fixtures/innertube` give exactly what Ciel 2.x's own code gives.
- [x] **Ask for the pages.** Home, explore, search, album, artist, playlist, radio and library, page by page and by country. *Check:* each one answers live, signed out.
- [ ] **Accounts.** Sign-in window, saved sealed; logins and channels; likes; history reporting. *Check:* tests for the signature, the channel choice and the history addresses. The owner signs in to try it for real: *still to do.*
- [x] **Find the sound.** Signed-out player, three tries, refusals remembered for ten minutes, and a plain reason when a song cannot play. *Check:* tests for each reason, and real songs.
- [x] **Play the sound.** `ciel-audio` decodes, seeks, crossfades and sets the volume. *Check:* tests on made-up sound, then real songs.
- [x] **The queue.** Shuffle, repeat, AutoPlay, jumping, hand-queued songs, resume. *Check:* 2.x's own queue tests, carried over.
- [x] **A bare test window.** Search, play, pause, skip, seek, and the queue. It leaves when phase 3 draws the real screens. *Check:* a real queue plays, seeks and skips.

## Trying it for real

These need the internet, so they are not part of the usual checks. The second also needs speakers, and plays silently.

- `cargo test -p ciel-core --test youtube_live -- --ignored --nocapture` asks for every page, and for the Debug page's 20 songs.
- `cargo test -p ciel-app -- --ignored --nocapture` plays a real queue: seek, pause, skip, fade, and resume after a restart.

## Left for later

- Editing playlists and saving albums get their buttons in phase 4, with the pages that hold them.
- Signing in on macOS and Linux comes in phase 5.
