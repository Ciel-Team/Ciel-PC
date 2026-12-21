# Phase 8 task list

Phone, parties, Replay and the desktop extras. Each piece is copied from the 2.0.5 code; a box is ticked once its check was done.

- [x] **The desktop extras**: the mini player, the tray menu, the taskbar player and its buttons, and media keys (`screens/outside`, `ciel-platform/src/shell`). *Check:* the full check passes, and the taskbar player was seen on screen showing the song. The mini player and tray menu were not tried on screen.
- [x] **Sleep timer**, in the playing song's menu: after this song, 5 to 60 minutes, a custom length, and a fade over the last 30 s (`player/engine/sleep.rs`). *Check:* tests cover the fade curve and the wording; not tried on screen.
- [x] **Live presence**: a ping to `listen.ciel.party/api/presence` every few minutes with a random id and "pc", and a goodbye on close (`ciel-core/src/presence.rs`). *Check:* the id test. The server answered 502 while this was written, so a real ping was not seen to count.
- [x] **The updater**: GitHub's latest release of `diimhaze/Ciel-Desktop` 10 s after opening and every six hours, the popup once a session for each newer one, download with size and SHA-256 checks, and Install Now (`ciel-core/src/updates.rs`, `screens/updates.rs`, `ui/update.slint`). *Check:* against the real 2.0.5 release, an older copy is offered `-win-x64.exe`. A real download of its `SHA256SUMS` passes the checks, and a wrong sum is refused with nothing left behind. The popup and Install Now were not seen.
- [x] **Settings**: a Settings page, opened from the account menu, links to the pages: Addons, Playback (new: AutoPlay, Automix, Blend Length, Crossfade), Sound and Downloads, Appearance, Desktop (new: Taskbar Player, Keep in System Tray, Ciel icon), Replay, and Software Update while one is waiting (`ui/pages/settings.slint`). *Check:* builds; not seen on screen.
- [x] **Replay**: each song heard is recorded and kept in `replay.jsonl` in the profile, in 2.x's session shape. The page has the four periods, top songs, artists and albums (each plays), and clearing. The story has 6 or 7 cards that move on by themselves, and Share saves the card as a PNG in Pictures › Ciel (`ciel-core/src/replay.rs`, `screens/replay.rs`, `ui/pages/replay.slint`). *Check:* tests cover counting, the summary, the file, and a line cut short by a crash (which caught a real bug). The page, story and share were not seen on screen.
- [x] **Listen Together**: start or join a party by code or invite link, see who is in it, copy the invite, host-only control, remove someone, leave. The player follows the party (700 ms checks, drift limit, seeks) and tells it what is done here; the queue from before comes back on leaving (`ciel-core/src/party`, `screens/party`, `ui/pages/listen-together.slint`, under Settings). *Check:* a real party was opened on `listen.ciel.party`, went live, set its clock and was left. Tests cover invite links, the clock, the party's position, finding a song in its queue and the member id hash against 2.x's. A party with 2.x or the phone was not tried; the page was not seen.
- [x] **Ciel Connect**: phones found by mDNS, at the default gateway and at their last address; pairing with the six-digit code; sealed sessions; the phone's Load plays here and its controls work this player; Play There hands the queue to a phone and the page becomes its remote; Play Here brings it back (`ciel-core/src/connect`, `screens/connect`, `ui/pages/connect.slint`, under Settings). Pairing keys are kept sealed by Windows. *Check:* the crypto matches 2.x's fixed vector byte for byte, and pairing then resuming passes against a stand-in phone written from the protocol. Your phone was not tried.
- [x] **The AI models are fetched when first needed** (added on request): the Automix and karaoke models (32 MB) are no longer inside `ciel.exe`. The first time one is needed it comes from the release this copy came from, `github.com/diimhaze/Ciel-PC/releases/download/v<version>/<file>` (or, failing that, the phone's public `aimodels` release, which has every model but Automix's and karaoke's), and is kept only if its size and SHA-256 match the ones built in (`ciel-app/src/models.rs`). A build from source uses the repository's copy. *Check:* a test holds the built-in sums to the repository's files. No release carries them yet, so a real download was not seen.

## Every release must carry

`beat_this_final0_q8.onnx` and `vocals_umxhq_int8.onnx` from `crates/ciel-audio/models`, unchanged, as assets beside the installers. Copies older than the release find their models there; changing a model means changing its sum in `analysis/models.rs`.

## Not checked

- Ciel Connect with your phone, and a party with 2.x or the phone.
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
- Listen Together: in a host-only party a member's own pause is undone too; a moved song sends the whole queue; leaving on close is left to the server's timeout; the kick block lasts only while Ciel is open.
- Ciel Connect: the addon relay, lyrics and likes are not shared yet; discovery asks on the default network only; a cancelled pairing leaves the phone's question until it times out; the place in the song after a handover relies on the engine taking orders in turn.
