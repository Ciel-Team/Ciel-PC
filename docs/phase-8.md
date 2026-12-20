# Phase 8 task list

Phone, parties, Replay and the desktop extras. Each piece is copied from the 2.0.5 code; a box is ticked once its check was done.

- [x] **The desktop extras**: the mini player, the tray menu, the taskbar player and its buttons, and media keys (`screens/outside`, `ciel-platform/src/shell`). *Check:* the full check passes, and the taskbar player was seen on screen showing the song. The mini player and tray menu were not tried on screen.
- [x] **Sleep timer**, in the playing song's menu: after this song, 5 to 60 minutes, a custom length, and a fade over the last 30 s (`player/engine/sleep.rs`). *Check:* tests cover the fade curve and the wording; not tried on screen.
- [x] **Live presence**: a ping to `listen.ciel.party/api/presence` every few minutes with a random id and "pc", and a goodbye on close (`ciel-core/src/presence.rs`). *Check:* the id test. The server answered 502 while this was written, so a real ping was not seen to count.
- [x] **The updater**: GitHub's latest release of `diimhaze/Ciel-Desktop` 10 s after opening and every six hours, the popup once a session for each newer one, download with size and SHA-256 checks, and Install Now (`ciel-core/src/updates.rs`, `screens/updates.rs`, `ui/update.slint`). *Check:* against the real 2.0.5 release, an older copy is offered `-win-x64.exe`. A real download of its `SHA256SUMS` passes the checks, and a wrong sum is refused with nothing left behind. The popup and Install Now were not seen.
- [x] **Settings**: a Settings page, opened from the account menu, links to the pages: Addons, Playback (new: AutoPlay, Automix, Blend Length, Crossfade), Sound and Downloads, Appearance, Desktop (new: Taskbar Player, Keep in System Tray, Ciel icon), Replay, and Software Update while one is waiting (`ui/pages/settings.slint`). *Check:* builds; not seen on screen.
- [x] **Replay**: each song heard is recorded and kept in `replay.jsonl` in the profile, in 2.x's session shape. The page has the four periods, top songs, artists and albums (each plays), and clearing. The story has 6 or 7 cards that move on by themselves, and Share saves the card as a PNG in Pictures › Ciel (`ciel-core/src/replay.rs`, `screens/replay.rs`, `ui/pages/replay.slint`). *Check:* tests cover counting, the summary, the file, and a line cut short by a crash (which caught a real bug). The page, story and share were not seen on screen.
- [ ] **Ciel Connect** (phone pairing, control and handing music over) and **Listen Together** (parties). Not started. They come to about 4,200 lines in 2.x. Checking them needs your phone and a party with 2.x.

## Not checked

- Every new screen on screen: Settings, Playback, Desktop, Replay and its story, Share, the update popup, the sleep timer menu.
- Install Now: what 3.0's installer accepts is for phase 9.

## Different from 2.x

- Replay lives in `replay.jsonl`, one line a song, where 2.x used the browser's IndexedDB. Phase 9 carries the old sessions over; the fields are the same.
- Settings has no search box: it has eight rows.
- Content Preference (hide AI music, prefer music only), YouTube Premium Audio, sharing activity to YouTube as a switch, and Stats for Nerds are not here: none of them exists in the player yet.

## Shortcuts

Each is marked `shortcut:` in the code.

- The sleep timer's custom length moves 15 minutes a step where 2.x has a slider.
- Release notes show as plain text, Markdown marks included.
- Install Now runs the installer with 2.x's NSIS switches.
- Replay's story plays no clips of the songs.
