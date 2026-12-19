# Phase 2 task list

YouTube Music and the player core. Each task ends with its own check.

- [ ] **Read the pages.** `ciel-core/src/youtube/` turns YouTube Music's replies into songs, albums, artists, playlists and shelves. *Check:* the 12 catalogue replies in `fixtures/innertube` give exactly what Ciel 2.x's own code gives.
- [ ] **Ask for the pages.** Home, explore, search, album, artist, playlist, radio and library, page by page and by country. *Check:* each one answers live, signed out.
- [ ] **Accounts.** Sign-in window, saved sealed; logins and channels; likes; history reporting. *Check:* tests for the signature, the channel choice and the history addresses. The owner signs in to try it for real.
- [ ] **Find the sound.** Signed-out player, three tries, refusals remembered for ten minutes, and a plain reason when a song cannot play. *Check:* tests for each reason, and real songs.
- [ ] **Play the sound.** `ciel-audio` decodes, seeks, crossfades and sets the volume. *Check:* tests on made-up sound, then real songs.
- [ ] **The queue.** Shuffle, repeat, AutoPlay, jumping, hand-queued songs, resume. *Check:* 2.x's own queue tests, carried over.
- [ ] **A bare test window.** Search, play, pause, skip, seek, and the queue. It leaves when phase 3 draws the real screens. *Check:* a real queue plays, seeks and skips.
