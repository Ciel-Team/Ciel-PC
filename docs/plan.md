# Ciel Desktop in Rust and Slint: the plan

Based on `diimhaze/Ciel-Desktop` at commit `dfdb167` (version 2.0.5, build 6), read on 2026-12-19, and corrected the same day with what the [Phase 0 trials](trials.md) showed. AutoMix also draws on `diimhaze/Ciel` (Android) at commit `0e2a2a1`.

## 1. The short version

**What happens:** the desktop app is rebuilt in Rust, with its screens drawn by Slint. It keeps the same look, ID, accounts, services and files. The web app, browser extension, website and Android app are not changed.

**Where it lives:** here, in `diimhaze/Ciel-Slint`. The TypeScript project, `diimhaze/Ciel-Desktop`, is never deleted or rewritten.

**Why it is a big job:** today's desktop app is a small Electron wrapper around the web app. Nearly every screen and feature lives in the web app's code, so all of that has to be rebuilt, not only the wrapper. That is about 69,000 lines of code and 32 page addresses.

**How we keep it safe:**

1. The current app stays in place and keeps working until the new one matches it.
2. The hardest parts are tested first, in a small trial. If one fails, we find out before building the rest.
3. Work goes in 10 phases. Each ends with something you can open and check yourself.
4. Users move over through the normal in-app update. Their old data is copied, never deleted.

**Three honest limits:**

- **It will not be 100% free of web technology.** Google, Spotify and Discord sign-in are web pages. The new app borrows the one built into the computer, opens it only when needed, then closes it. Everything you normally see is Slint.
- **Some songs will not play.** Age-restricted songs and Premium sound quality need a way past YouTube's protection, which this app does not include. Ciel shows such a song as unavailable, with a button to open it in YouTube Music. [The trial](trials.md) explains why.
- **"Same look" means side-by-side matched, not pixel-identical.** Slint draws text slightly differently from Chrome. Sizes, colours, spacing, wording and animation timing will match.

## 2. What must stay exactly the same

This is the contract. Each line gets an automatic check.

### Identity

| Item | Value |
|---|---|
| App ID | `app.ciel.haze` |
| App name | `Ciel` (Linux program: `ciel`) |
| Link type | `ciel://` |
| Publisher name | `haze` |
| Profile folder | `app.ciel.haze` in the system's app-data folder |
| Library folder | `Music/Ciel`, with `cache`, `config`, `thumbnails`, `songs`, `lyrics` |
| Library fallback | `CielLibrary` in the profile folder |
| Update source | GitHub releases of `diimhaze/Ciel-Desktop` |
| Installer names | `Ciel-<version>-win-x64.exe`, `-win-arm64.exe`, `-mac-x64.dmg`, `-mac-arm64.dmg`, `-linux-x86_64.AppImage`, `-linux-aarch64.AppImage`, `-linux-amd64.deb`, `-linux-arm64.deb` |
| Main window | 1280 × 820, minimum 760 × 560, no system frame |
| Launch options | `--mini-player`, `--preview-profile` |

### Connectors and services

| Connector | What stays the same |
|---|---|
| YouTube Music | Same addresses, request headers, account and channel picker, and playback history. **Different:** songs always come from the signed-out VISIONOS player. Today's other players (YTMUSIC, WEB, MWEB) need the anti-bot token |
| Spotify | Same sign-in, library, playlists, search and Canvas clips |
| Discord | Application ID `1582195030787887228`, same activity card and buttons |
| Ciel Connect (phone) | Service `_ciel._tcp`, port `47231`, path `/connect`, version 1, identical encryption |
| Listen Together | `https://listen.ciel.party`, same invite codes |
| Add-ons | Same format, phone approval and `addon-auth.ciel.party` sign-in |
| JioSaavn, Apple artwork, signatures, Canvas | Same addresses and fallbacks |
| Lyrics | Same providers, same order, same saved preferences |
| Ciel links | Same `ciel.party` links, in both directions |

### Saved data

These files keep their names and layout: `settings.json`, `playback.json`, `ciel-desktop.json`, `ciel-extension.json`, `ciel-connect.json` and `ciel-addons.json`.

## 3. Main choices

| Need | Choice | Why |
|---|---|---|
| Screens | Slint 1.19, Skia renderer | 1.19 added `backdrop-blur`, which Ciel's frosted glass needs |
| Finding and fetching songs | `ureq` | Small, and proven in the sound trial |
| Sound decoding | `symphonia` and `ropus` | Pure Rust, and proven in the sound trial. No FFmpeg |
| Video decoding (Watch page, Canvas) | Decided in phase 4 | Windows' own decoder (Media Foundation). It won't read the split-up MP4 YouTube streams, so Ciel downloads the video and rewrites it as one plain MP4 first (`ciel-platform/src/remux.rs`). No FFmpeg |
| Normal sound output | `cpal` | Works on Windows, macOS and Linux |
| Exclusive sound (Windows) | Microsoft's `windows` library | Replaces the current C++ module |
| Sign-in pages | `wry` (the computer's own browser engine) | Avoids shipping a whole browser |
| Beat and vocal detection | `ort`, with the two AI models Ciel Android and Ciel Desktop already share | The files are identical in both apps |
| Key, energy and backup beat detection | Ciel Android's own analyser (`shared/native/analyzer`), moved to Rust | Replaces Essentia, the web-only library |
| Local database | SQLite (`rusqlite`) | Replaces the browser's storage |
| Installers | Keep `electron-builder`, only as a packing tool | Keeps update behaviour and file names the same |

**The moving background:** today it is a 6 MB video. Here it is a 0.5 MB sheet of 80 small pictures that fade into each other, so Home needs no video player.

**The font:** Ciel names DM Sans but never includes it, so Windows users see Segoe UI today. The Rust app uses the same one.

**Not used:** `rustypipe`, the existing Rust YouTube library. Its last release was April 2025, and Ciel's own YouTube rules are newer and measured.

**Licence:** the project stays GPL-3.0. Ported AutoMix files and the Android analyser (from Orchard) keep their AGPL-3.0 notices. Slint is used under its GPL option.

## 4. How the code is organised

Four parts, each with one job:

```text
Ciel-Slint/
├── Cargo.toml              list of parts and shared versions
├── docs/                   this plan and the trial results
├── trials/                 the Phase 0 trials, deleted once phases 2 to 4 have replaced them
├── crates/
│   ├── ciel-core/          knows things: accounts, search, queue, lyrics, settings
│   │   └── src/
│   │       ├── model/      tracks, albums, artists, playlists
│   │       ├── store/      settings files, database, protected secrets
│   │       ├── youtube/    catalogue, sign-in, stream finding
│   │       ├── connectors/ spotify, discord, addons, jiosaavn, apple, signature
│   │       ├── lyrics/     providers, parsing, timing
│   │       ├── connect/    phone pairing and control
│   │       ├── party/      Listen Together
│   │       ├── player/     queue, history, sleep timer, replay
│   │       └── links.rs    ciel:// and ciel.party links
│   ├── ciel-audio/         plays things: decoding, effects, crossfade, AutoMix, karaoke
│   ├── ciel-platform/      talks to the computer: tray, taskbar, media keys, updates, sign-in window
│   └── ciel-app/           shows things: the Slint screens and the code joining them up
│       ├── ui/
│       │   ├── tokens.slint    every colour, size, radius and timing
│       │   ├── components/     buttons, menus, cards, sliders
│       │   ├── shell/          sidebar, player bar, side panel, full-screen player
│       │   ├── pages/          one file per page
│       │   └── windows/        main, mini player, tray, taskbar player
│       └── src/            one small file per page, plus start-up
└── tests/                  shared sample data and reference screenshots
```

**Tidiness rules, checked automatically on every change:**

- One file, one job, at most 400 lines. Generated icon data is the only exception.
- Colours, sizes and timings appear only in `tokens.slint`.
- File names match the page or feature they hold.
- `ciel-core` never depends on the screens or the sound.
- Formatting is automatic, warnings count as failures, and unused code is removed.
- No "temporary" files, commented-out code or duplicate helpers.
- One command, `cargo xtask check`, runs every check.

## 5. The phases

Each phase gets its own detailed task list when it starts, written from what the previous phase taught us. Each is a separate pull request.

### Phase 0: prove the hard parts

Small throwaway trials. **Nothing else starts until these are answered.** The answers are in [trials.md](trials.md).

| Trial | Passes when | If it fails |
|---|---|---|
| Google sign-in in the system browser window | You reach YouTube Music signed in, on Windows, macOS and Linux | Stop and choose together. Google may refuse such windows, and this is the biggest unknown |
| Spotify and Discord sign-in | Both connect and survive a restart | Same |
| YouTube sound | The 20 songs on the Debug page behave as they do today, including a play past 70 seconds | Fix before continuing |
| The look | Home and the full-screen player, with frosted glass, live background and moving lyrics, run at 60 frames a second | Simplify one effect at a time, with your approval |
| Updating | A test copy of 2.0.5 updates itself to a Rust build: one app in the list, same shortcuts | Write the Windows installer script by hand with the same ID |
| Size and memory | Recorded next to the Electron app | Information only |

**You do:** sign in to your own accounts in the trial windows. I never handle your passwords.

### Phase 1: foundation

- Create the parts, the tidiness checks and the automated builds.
- Read and write all six existing data files without losing unknown entries.
- Add protected storage for secrets, `ciel://` links, single-copy launch and preview profiles.
- Take [reference screenshots](../tests/reference-screenshots/README.md) of every current screen: light, dark, each colour palette, narrow and wide.

**Moved, so that nothing sits empty:** `ciel-audio` starts in phase 2 and the database in the first phase that stores something in it.

**Windows only so far:** protected storage, and opening `ciel://` links. macOS and Linux need theirs before phase 5.

**Builds:** every change is checked on Windows and Linux. macOS is checked on request, because its build minutes cost ten times as much.

**Done when:** an empty Ciel window opens with the right ID, and a copy of a 2.0.5 profile opens and saves unchanged.

### Phase 2: YouTube Music and the player core

- Catalogue: home, explore, search, album, artist, playlist, radio and library.
- Accounts: sign-in, channel switching, likes and history reporting.
- Streams: finding, retries, and a clear message with an "open in YouTube Music" button for songs that cannot play.
- Queue: shuffle, repeat, autoplay, crossfade and resume where you left off.

**Done when:** a plain test window plays, seeks and skips through a real queue. All saved sample replies in `fixtures/innertube` read the same as in the web code.

### Phase 3: the frame and shared pieces

- Tokens, fonts, icons, and light, dark, high-contrast and reduced-motion modes.
- Buttons, menus, dialogs, sliders, switches, cards, shelves, track lists, loading placeholders and messages.
- Sidebar, player bar, side panel, window buttons, backdrop, welcome screen and all keyboard shortcuts.

**Done when:** you compare old and new side by side and approve. This sets the standard for every later page.

### Phase 4: everyday pages

- Home, Moods, Explore, Radio, Search, Album, Artist, Playlist, Browse, Library and its sections, and Not Found.
- The full-screen player, Up Next, song info and the Watch (video) page.

**Done when:** you can use it as your daily player, and every page matches its screenshots.

### Phase 5: connectors and lyrics

- Spotify, Discord, add-ons, JioSaavn, Apple moving artwork, artist signatures and Canvas.
- All lyrics providers, plus word-by-word lyrics rebuilt in Slint. The current lyrics display is a web component, so it cannot be reused.

**Done when:** each connector passes its saved samples and one real check with your account.

### Phase 6: downloads, local music and sound tools

- Downloads with tags, covers, lyrics and moving artwork. Local music folders.
- Audio Lab: equaliser, tone, reverb, 8D and spatial sound.
- Windows exclusive output, including its automatic fall back to normal output.

**Done when:** files made by the old app open in the new one, and the reverse. Effects match recordings of the current app within a set tolerance.

### Phase 7: AutoMix and karaoke

- Run the two shared AI models: `beat_this_final0_q8.onnx` (beats) and `vocals_umxhq_int8.onnx` (vocals).
- Move Ciel Android's analyser to Rust, about 1,500 lines of C++. It finds the key, energy, intro, outro and backup beats. This removes Essentia.
- Move the desktop mixing engine to Rust, so mixes and the AutoMix overview stay as they are on desktop.
- Karaoke keeps the desktop's current vocal model. Android's newer karaoke model (`stems_scnet_q8.onnx`, 27 MB) is a possible later upgrade.

**Done when:**

- The Rust analyser gives the same numbers as Android's C++ on the same songs.
- The same song pairs get the same kind of mix as today's desktop app, with beats within 10 ms.

**Expected difference:** the shown key, and songs where the beat model finds nothing, may differ from today's desktop app, because Android's analyser replaces Essentia there. Its confidence scores may use a different scale, so the mixing limits must be checked against it.

### Phase 8: phone, parties, Replay and desktop extras

- Ciel Connect and Listen Together, tested against the current Android app and server.
- Replay stories and sharing, sleep timer and live presence.
- Mini player, tray menu, taskbar player and buttons, media keys, and the updater.
- All settings pages.

**Done when:** your phone pairs, controls and hands over music both ways, and a party works between the old and new apps.

### Phase 9: moving users over

1. **Release 2.1.0, still Electron.** It adds one thing: copying data only the old app can read (preferences, Replay history, local music list, downloads list) into `migration.json`, with accounts and secrets in protected form. On Windows the Rust app already opens secrets protected by 2.x, so those may not need copying.
2. **Release the Rust app as 3.0.0 beta.** Marked as a pre-release, so 2.x users are not updated automatically.
3. **Wait at least four weeks**, fixing what testers find.
4. **Release 3.0.0.** On first start it copies the old data in and leaves the originals alone.
   - Someone who skipped 2.1.0 sees a message offering to install that first.
   - If a sign-in cannot be carried over, Ciel asks for it once.

**Where releases go:** `diimhaze/Ciel-PC`, this repository: the update check and the AI-model downloads read its releases without signing in, so it must be public before the first release. 2.x still looks in `diimhaze/Ciel-Desktop`, so a 2.x user is moved over by a release there. Every release also carries the two AI models as assets (`docs/phase-8.md`, "Every release must carry").

**Going back:** reinstalling 2.1.0 works, because its data is never deleted. Changes made in 3.0 to preferences or Replay would not carry back.

## 6. How "same" gets checked

- **Look:** the same screen, size and theme from both apps, side by side. You approve each group.
- **Behaviour:** the project has 182 test files with about 690 tests. Each one covering desktop behaviour gets a Rust version. Any left out is listed with a reason.
- **Services:** the saved sample replies in `fixtures/` are read by both versions, and the results must match.
- **Phone pairing:** the shared encryption test values must match exactly.
- **Systems:** Windows, macOS and Linux, on both Intel/AMD and ARM. macOS and Linux need a real machine for sound and window checks.
- **Accessibility:** keyboard-only use and a screen reader on every page.

## 7. Risks, most serious first

| Risk | Plan |
|---|---|
| Google refuses sign-in inside the app | It works on Windows, tested in Phase 0. macOS and Linux still need the same test |
| YouTube refuses some visitors | Seen in Phase 0: some signed-out visitors only get the start of every song. Signing in does not help. Since 2026-12-20 Ciel becomes a new visitor, up to five times, when one is refused. If all five are, it says so plainly and offers to open the song in YouTube Music |
| YouTube changes its system mid-project | Keep all YouTube rules in one folder, and copy over fixes made to the web app |
| The web app gains features meanwhile | Hold new desktop features from phase 4, or list each one to add before 3.0 |
| AutoMix sounds different | Use the models and analyser Android already uses, and compare with recordings. If needed, ship 3.0 beta without it, but not 3.0 itself |
| Linux computers without the system browser part | The `.deb` installs it. The AppImage shows a clear message |
| Discord connection uses your personal account token | Same as today, with the same risk that Discord objects. The token moves from a plain file to protected storage, so going back to 2.1.0 means reconnecting Discord |
| Two versions of the same logic afterwards | Unavoidable. Shared samples in `fixtures/` catch differences between web and desktop |

## 8. Left out on purpose

- The browser-extension page, extension update notices and phone-width layout. They exist for the web and cannot appear in the desktop app.
- New features, redesigns and new settings.
- A shared Rust engine for the web app.
