# Ciel desktop: handoff

Updated 23 December 2026. This is the project's only documentation, besides `CANT_DO.md`
(everything left undone, and why) and the licence and notice files.

## Where things stand

- The app is **Dioxus Desktop** over a Rust backend. The Slint UI is gone.
- Work is on the local branch `migration/dioxus-rust` in `C:\Users\abbas\Ciel-Slint`, made from
  `phase-4` (`acbd7b9`, [diimhaze/Ciel-PC pull request 3](https://github.com/diimhaze/Ciel-PC/pull/3)).
  **Nothing on this branch is committed or pushed.**
- **Built and run on Windows 11 only.** The Dioxus app has never been compiled for macOS or Linux.
- **The migration is not feature-complete.** See the rows marked *not ported* and *blocked* below.
- The phone and TV apps were changed too, in `C:\Users\abbas\Ciel-Android` (`diimhaze/Ciel` at
  `670f366`). **Not committed.** Both apps compile and their unit tests and lint pass (dev
  flavour); neither has been run on a phone or TV by us.
- Dioxus is `0.8.0-alpha.4`, a pre-release, pinned in `crates/ciel-ui/Cargo.toml`.

## Build, run, test, package

Needs: stable Rust (1.100.1 was used) with a C compiler (MSVC on Windows) for the C inside some
dependencies, and the WebView2 runtime (part of Windows 11). The installer needs NSIS 3. Linux
packages are listed in `.github/workflows/check.yml`; macOS needs the Xcode command line tools.

```powershell
cargo run -p ciel-ui                  # a development copy, with its own data
cargo run -p ciel-ui -- --preview-profile=name
cargo xtask check                     # 400-line files, fmt, clippy -D warnings, test --locked
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo xtask package                   # installer and AI models into target/dist
```

When NSIS isn't installed in `Program Files`, set `MAKENSIS` to `makensis.exe` first. Stop a
running copy before building: Windows locks the program file.

Live tests, run by hand (they are `#[ignore]`d, and need the internet, speakers or a network):

```powershell
cargo test -p ciel-core --test youtube_live -- --ignored --nocapture
cargo test -p ciel-platform --test video_live -- --ignored --nocapture
cargo test -p ciel-runtime -- --ignored --nocapture
```

`CIEL_SAMPLES=<folder of audio files>` with `cargo test -p ciel-audio every_kind -- --ignored`
checks each format. `LASTFM_API_KEY` and `LASTFM_SECRET`, if set at build time, give Last.fm a
key; otherwise the listener types their own.

## Architecture

```text
crates/ciel-ui/        the only UI (Dioxus); builds the program `ciel`
  src/                 app, sidebar, keys, tray; pages/ panel/ player/ ui/ welcome/ spotify/ style/
  assets/              fonts, icons, brand art, licence texts
crates/ciel-runtime/   the player, sessions, downloads, party, Connect, replay
crates/ciel-core/      music sources, lyrics, saved files, wire protocols
crates/ciel-audio/     decoding, resampling, 48 kHz mix, effects, AutoMix, karaoke, time stretch
crates/ciel-platform/  what each system provides: secrets, devices, shell, video, Bluetooth
xtask/                 `check` and `package`
installer/             NSIS script and the Linux desktop entry
tests/                 pictures of the old app's screens
```

Dependencies go one way: `ciel-ui` → `ciel-runtime` → `ciel-core`, `ciel-audio`, `ciel-platform`
(`ciel-platform` uses `ciel-core`). UI and backend are one process and talk through typed Rust
calls and channels: no local server, no IPC. (Ciel Connect and Ciel Link listen on the local
network, for other devices only.) The runtime owns the queue and the audio; the UI
draws what it says and sends requests. Dioxus draws through the system's WebView (WebView2,
WebKit, WebKitGTK), so a DOM and CSS exist while it runs, all produced from Rust.

The UI is matched to Ciel Desktop's Electron app (2.0.6 installed; React source `Ciel-Web` at
`82ab75e`). Its compiled Tailwind is embedded in `ciel-ui/src/style`, with the extra rules in
the `OWN` constant there.

## Platforms

| | Windows | macOS (Apple silicon, Intel) | Linux |
| --- | --- | --- | --- |
| Compiled and run | yes | no | no |
| Release file | NSIS installer (run on Windows) | `.dmg` (script only) | `.tar.gz` (script only) |
| Secrets | DPAPI | Keychain | Secret Service |
| Music video | Media Foundation | AVFoundation | none |
| Choose output device, exclusive output | yes (WASAPI) | no | no |
| Taskbar player and buttons | yes | no | no |
| Tray, mini player | yes | untested | untested |
| Media keys | yes | souvlaki, untested | MPRIS, untested |
| Spotify | yes | untested | not supported |

The `release` and `check` workflows name all four targets (`windows`, `ubuntu-22.04`,
`macos-latest`, `macos-15-intel`). On `main` the Linux build failed once and cancelled the Mac ones.

## Phone and TV apps

Two protocols, paired together (see "One pairing" below):

- **Ciel Connect** (phone only): the phone takes over the computer's sound. Unchanged.
- **Ciel Link** (phone and TV): pairing, remote control, moving a queue across, library sync and
  audio files. It is the Android app's own protocol (`data/link/`), written again in Rust.
  Settings › Connect to Phone on the computer; Settings › Connected devices on the phone and TV
  (new on the phone: 2.1.6 had the screen but never opened it, and never started Link there).

| What | Value |
| --- | --- |
| Pairing (only while a code is on screen) | TCP 47802, a 6-digit code, ECDH P-256 |
| Requests | TCP 47801, each signed with the pair's key (HMAC-SHA256) |
| Line the computer holds open to the phone or TV | WebSocket 47803, AES-256-GCM |
| Bluetooth service (RFCOMM) | `594d2b9d-86fe-478f-8f35-7d087eecfbdd`, same signed requests |
| Files | `/files/start`, `/files/chunk`, `/files/finish`; each piece AES-256-GCM |

Files go straight from one device to the other, over the network, else over Bluetooth (pair the
two in the system's Bluetooth settings first). No server is involved, so nothing costs money.

**Camera scan.** The computer's code is a `https://ciel.party/pair?…` link. The phone app claims
it and asks "Link to …?" before pairing. With no network the two pair over Bluetooth. Opening
offline needs the released, signed app: ciel.party's `assetlinks.json` lists only its
certificate, and the web page hands the link to `app.ciel.haze`. A locally built "Ciel Dev"
opens it only after adding ciel.party under Android's "Open by default"; typing the code works
without that. Control and library sync still need a network.

**One pairing.** Ciel Connect (playback, add-ons) and Ciel Link (files, libraries, TVs) are
joined: whichever way a phone and computer pair, each side makes the other half's key from the
one they made (`connect_key`/`link_key` in `ciel-core/src/link`, `LinkBond.kt` on the phone,
with the same test values). A scanned or typed code carries each side's Connect identity in
`/pair`; the Pair button's session carries Link identities in a `link` message, which also joins
phones paired before. Forgetting either half forgets both. Older phone apps ignore the new
fields and get only their own half. A code-made pairing is as strong as the Link code exchange
(the six digits cross the network in the clear); Pair still compares codes by eye.
Phone screen: Settings › Connected devices. Computer: Settings › Connect to Phone.

**Building the apps.** JDK 21 and the SDK are in `C:\Users\abbas\AndroidTools`. Set `JAVA_HOME`
and `ANDROID_HOME`, then `gradlew.bat :app:assembleDevDebug :tv:assembleDevDebug
--max-workers=1 --no-parallel`. Without those two flags the APK packaging step deadlocked here.
Release signing needs the owner's key.
Receiving is off until switched on. Audio only, up to 1 GB. The computer keeps what arrives in
Local Music, the apps in `Music/Ciel`.

**Away from home.** Remote control and library sync can go through a relay, off until switched
on; files and pairing never do. The server is `relay/worker.js` (`node relay/check.mjs`), meant
deployed to `link.ciel.party` on 2026-12-23 as the `ciel-link-relay` worker. Check it end to end
with `cargo test -p ciel-core comes_round -- --ignored` and
`cargo test -p ciel-runtime from_elsewhere -- --ignored`. The computer only receives through it; it
doesn't call phones or TVs that way.

## Data, migration and rollback

- Profile: `%APPDATA%\app.ciel.haze` (macOS `~/Library/Application Support/app.ciel.haze`, Linux
  `~/.config/app.ciel.haze`), the same folder Ciel 2.x uses. Files: `settings.json`,
  `playback.json`, `ciel-desktop.json`, `ciel-extension.json`, `ciel-connect.json`,
  `ciel-addons.json`, `ciel-scrobbles.json`, `replay.jsonl`, `automix/`.
- Downloads and Local Music copies are in `Music/Ciel`.
- Ciel Link adds `linkId`, `linkDevices` (sealed), `linkReceive` and `linkShare` to
  `settings.json`.
- A copy run from the project, or with `--preview-profile`, gets its own profile and never
  opens `Music/Ciel`. An installed copy is one with a `resources` folder beside the program, or
  inside a Mac app bundle (`ciel-core/src/identity.rs`).
- Secrets are sealed by the operating system. The add-on list is sealed too.
- **From 2.x:** the JSON files are read as they are, and unknown keys are kept. What 2.x keeps
  in its browser storage (Replay history, Local Music, several preferences) comes over only
  from `<profile>/migration/migration.json`, which a Ciel 2.1.0 must write. **2.1.0 is not
  released** (its exporter is uncommitted in the Ciel-Desktop repository), so today those do
  not carry over. Its fields: `version` 1, `app`, `exportedAt` (ms), `localStorage` (key to
  text), `replay` (sessions, same shape as `replay::Session`), `localMusic`
  (`[{name, file}]`, files under `migration/local/`). The importer
  (`ciel-core/src/migration.rs`) never replaces what is already there.
- **Before trying it on real data**, copy the profile folder and `Music/Ciel`. 2.x's data is
  not deleted, and reinstalling 2.x works, but preferences and Replay changed in 3.0 don't go
  back. The installer writes into 2.x's folder and removes Electron's files by name; it has
  never been run over a real install.

## Providers: what to expect

- **YouTube Music** streams are always fetched as a signed-out visitor: YouTube refuses the
  open player any request carrying an account. Some visitors get only a song's first part;
  Ciel becomes a new visitor up to five times. Age-restricted songs and Premium's 256 kbps
  don't play (the Premium switch therefore changes nothing).
- **Sign-in** (Google, Spotify, Discord) is the service's own page in a WebView. Testing used a
  signed-out preview profile, so **nothing that needs an account has been tried** in this UI.
- **Apple Music, Deezer and Qobuz** lists are read from each one's own web player, as
  Spotify's are. No signed-in reply has been seen, so some field names are from memory, and
  their terms haven't been checked. On macOS, Disconnect may leave you signed in (not tried):
  wry ignores a page's folder there and keeps cookies in the system's shared store. This
  holds for Spotify too.
- **Spotify** is read from Spotify's own page, open out of sight. Spotify's terms don't allow
  automated reading, as was so with 2.x.
- **Apple Music**: the public catalogue, artist pictures and moving covers. No playback.
- **Add-ons**: none is built in. Encrypted HLS and DASH are refused.
- **Lyrics translation** uses Google Translate's unofficial address.
- **Updates and model downloads** read GitHub releases without signing in. A private Ciel-PC
  would break updates; models fall back to the phone's public `aimodels` release. Each release
  carries every model, copied from there by `release.yml`.

## Before pushing anything

`.github/workflows/sync.yml` copies every branch and tag pushed here to the twin repository
`Ciel-Team/Ciel-PC` (and back). It ran and passed when `phase-4` was pushed, so the twin has that
branch. If the project is to be private, set **both** repositories
private first, and check releases, forks and packages. GitHub showed `diimhaze/Ciel-PC` and
`diimhaze/Ciel-Web` as public when the plan was written.

## Feature matrix

**Sources:** W = `Ciel-Web`; P = Ciel-PC before this migration (`phase-4`); Q = `Ciel.zip`
(Qt/C++), paths under `Ciel/`; E = `Ciel1.zip` (egui/Rust), paths under `Ciel1/`.
**Before:** what Ciel-PC had. **Tests:** *app* = used in the running Windows app; *unit* =
automated tests; *live* = a live test run by hand in an earlier phase; *untried* = needs the
account, device or system named. **OS:** *all* = written for all three, only Windows ever
built; *Win* = Windows only. **State** is one of *ported*, *already implemented*, *adapted*,
*blocked*, *not applicable*, or *not ported* (possible, not done).

### Catalogue and accounts

| Feature | Sources | Before | Rust · UI | Needs | Tests | OS | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| YouTube Music sign-in, session, channels, sign-out | W `desktop/src/main.ts`, `app/src/extension/useYtAuth.ts`, `app/src/shell/AccountButton.tsx`; P `ciel-core/src/youtube/session.rs` | yes | `core/youtube/session.rs` · `ui/sign_in.rs`, `ui/account.rs` | Google account, WebView | unit; sign-in untried | all | ported |
| Home, suggestions, picks, recently played | W `app/src/pages/HomePage.tsx`, `app/src/data/music/` | yes | `core/youtube/pages.rs`, `core/picks.rs`, `core/feed/` · `runtime/feeds.rs`, `ui/pages/home.rs` (arranged as the Android app, not Electron) | internet | app, unit; recently played untried | all | ported |
| Search and suggestions | W `app/src/pages/SearchPage.tsx`, `app/src/components/music/SearchField.tsx` | yes | `core/youtube/catalogue.rs` · `ui/pages/search` | internet | app, unit | all | ported |
| Explore, moods, genres, charts, See All | W `app/src/pages/ExplorePage.tsx`, `MoodsPage.tsx`, `BrowsePage.tsx` | yes | `core/youtube/charts.rs`, `core/moods.rs`, `core/feed/` · `ui/pages/explore.rs`, `browse.rs` | internet | app, unit | all | ported |
| Radio and stations | W `app/src/pages/RadioPage.tsx` | yes | `runtime/radio.rs` · `ui/pages/radio` | internet | app, unit | all | ported |
| Albums, artists, playlists, artist catalogue | W `app/src/pages/AlbumPage.tsx`, `ArtistPage.tsx`, `PlaylistPage.tsx` | yes | `core/youtube/pages.rs`, `artist_catalog.rs` · `ui/pages/list.rs`, `artist.rs` | internet | app, unit | all | ported |
| Library, likes, add to library and playlists | W `app/src/pages/LibraryPage.tsx`, `app/src/data/music/library.ts` | yes | `core/youtube/edits.rs` · `ui/pages/library.rs` | account | untried | all | ported |
| Own library when signed out (follows, saves) | W `app/src/state/ownLibrary.ts` | partly | `runtime/own_library.rs` · `ui/pages/library.rs` | none | app, unit | all | ported |
| Listening history, playback reporting | W `app/src/playback/historyReporting.ts` | yes | `core/youtube/history.rs`, `runtime/player/report.rs` | account | unit; untried | all | already implemented |
| Stream finding, retries, byte ranges, refusals | W `app/src/playback/youtube/` | yes | `core/youtube/streams.rs`, `audio/remote.rs` | internet | app, live, unit | all | adapted: signed-out streams only |
| Premium audio, age-restricted songs | W `app/src/playback/youtube/premium.ts`, `botguard.ts` | no | none | anti-bot token | none | n/a | blocked: needs forged tokens |
| Music videos, video versions, quality | W `app/src/playback/youtube/videoDeck.ts`, `app/src/shell/VideoQuality.tsx` | yes | `core/youtube/versions.rs`, `platform/remux.rs`, `video.rs` · `ui/player/video` | system decoder | app, live | Win, macOS | ported |
| Spotify sign-in, library, playlists, search, matching, import | W `app/src/pages/SpotifyPage.tsx`, `app/src/data/spotify/` | yes | `core/spotify.rs`, `runtime/spotify.rs` · `ui/spotify`, `ui/pages/spotify` | Spotify account | unit; signed in untried | Win, macOS | ported |
| Playlists and liked songs from Apple Music, Deezer and Qobuz | none: new here | no | `core/accounts.rs` · `ui/accounts`, `ui/pages/accounts.rs` | an account there | app (stand-in pages under Node), unit; signed in untried | Win, macOS | new |
| JioSaavn | W `desktop/src/jiosaavn.ts`, `app/src/addons/jiosaavn.ts`; E `src/sources.rs` | no | none | decrypting stream links | none | n/a | blocked: links are DES-scrambled |
| Add-on servers: list, health, verification, search, play | W `app/src/addons/`, `desktop/src/addons.ts` | partly | `core/addons.rs`, `addons/` · `ui/pages/settings/addons.rs` | a server | app (test server), unit | all | ported |
| Play from add-ons, Upgrade and Revert, add-on downloads | W `app/src/addons/resolve.ts`, `upgrade.ts` | no | `core/addons/takeover.rs`, `runtime/player/loading` · song menu | a server | app, unit | all | ported |
| HLS and DASH add-on songs | W `app/src/addons/media.ts`, `app/src/playback/manifestFile.ts` | no | `core/addons/manifest.rs` · none | a server | app (test server), unit | all | adapted: the whole song is fetched before it plays; MP4 pieces only, no MPEG-TS |
| Add-on phone pairing code entry | W `app/src/pages/AddonsPage.tsx` | no | none | phone | none | n/a | not ported |
| Script modules and source registry | Q `core/native/provider_host/`, `providers/`; E `src/sources.rs` | no | none | a script engine | none | n/a | not ported: add-on servers are Ciel's plug-in route |

### Apple, Canvas and pictures

| Feature | Sources | Before | Rust · UI | Needs | Tests | OS | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Apple catalogue, artist art, moving covers | W `app/src/data/apple/`; Q `app/src/integrations/apple_music_catalog.cpp` | yes | `core/apple/`, `runtime/motion.rs` · `ui/ui/motion.rs` | internet | app, live | all | ported |
| Apple Music subscriber playback | Q `app/src/playback/apple_music_stream.cpp` and siblings, `widevine_client.cpp`, `app/src/widevine_host/`, `providers/apple-music/src/playback.js`, `webToken.js` | no | none | breaking Widevine, a borrowed web token | none | n/a | blocked: see `CANT_DO.md` |
| Qobuz playback | Q `providers/qobuz/`, `app/src/providers/qobuz/`; E `src/sources.rs` | no | none | scraped secrets and decryption | none | n/a | blocked |
| Spotify Canvas, and saving it with downloads | W `app/src/data/spotify/canvas.ts`; Q `app/src/integrations/spotify_canvas.cpp` | no | `core/spotify/canvas.rs`, `runtime/files.rs` · `ui/spotify` | Spotify account | unit; untried | Win, macOS | ported |
| Ciel (community) Canvas clips | W `app/src/data/ciel/canvas.ts`; E `src/canvas.rs` | yes | `core/canvas.rs` · full player | a song that has one | unit; not seen | all | ported |
| Tidal Canvas | none of the sources has one | no | none | none | none | n/a | not applicable |
| Artist signatures | W `app/src/data/artistSignature.ts` | no | `core/signature.rs` · `ui/pages/settings/signature.rs` | add-on approval | unit | all | ported |
| Artwork colours and page tint | W `app/src/lib/artworkColor.ts` | yes | `core/pictures.rs` · `ui/ui/tint.rs` | none | app | all | ported |
| Sharpening small covers (Real-ESRGAN) | P `ciel-app/src/sharpen.rs` | yes | `runtime/sharpen.rs` · none | AI model | unit | all | adapted: kept, not called (Electron has none) |

### Lyrics

| Feature | Sources | Before | Rust · UI | Needs | Tests | OS | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Providers, order, settings, fallback | W `app/src/lyrics/`, `app/src/shell/LyricsSettings.tsx` | yes | `core/lyrics/` · `ui/panel/lyrics`, `settings/lyric_sources.rs` | internet | app, unit, live | all | ported |
| Plain, line, word timing; LRC and TTML | W `app/src/lyrics/parse.ts`, `ttml.ts`; E `src/lyrics.rs` | yes | `core/lyrics/lrc.rs`, `ttml.rs` · `ui/panel/lyrics` | none | app, unit | all | ported |
| Pronunciation and Google translation | W `app/src/lyrics/` | yes | `core/lyrics/translate.rs` · lyrics panel | internet | unit | all | ported |
| On-device and account translation, language choice | Q `app/src/lyrics/translation/`, `core/native/translation/`; E `src/translate.rs` | no | none | translation models or a service | none | n/a | not ported |
| Lyrics saved beside downloads | W `app/src/lyrics/localLyrics.test.ts` | yes | `runtime/downloading.rs` | none | app | all | ported |
| Lyrics from a paired phone | W `desktop/src/connect/` | yes | `runtime/connect/phone.rs` | phone | unit; untried | all | ported |

### Audio and player

| Feature | Sources | Before | Rust · UI | Needs | Tests | OS | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Opus, AAC, MP3, FLAC, WAV, AIFF, Vorbis, ALAC; Atmos refused | P `ciel-audio`; E `src/opus.rs`, `m4a.rs` | yes | `audio/decode.rs` | none | app, unit, live | all | already implemented |
| 48 kHz mix, resampling, seek, range streaming | W `app/src/playback/`; E `src/audio.rs` | yes | `audio/mix.rs`, `resample.rs`, `remote.rs` | none | app, unit | all | already implemented |
| Output device choice | W `desktop/src/exclusiveAudio.ts` | partly | `platform/outputs.rs` · `settings/playback` | WASAPI | app (list) | Win | ported |
| Exclusive output | W `desktop/src/wasapiHost.ts` | yes | `platform/exclusive.rs` · `settings/playback/exclusive.rs` | WASAPI | live (earlier phase); not reopened here | Win | adapted: fixed 48 kHz |
| Equaliser, tone, spatial, 8D, reverb | W `app/src/playback/audioLabGraph.ts`, `spatialAudioGraph.ts`, `reverbAudioGraph.ts` | yes | `audio/lab/` · `settings/lab.rs` | none | unit, app; not judged by ear | all | ported |
| Speed, pitch, keep pitch | P `ciel-app` sound settings | yes | `audio/stretch/` · no controls | none | unit | all | adapted: Electron has no controls, so the new UI has none |
| Time stretching in Rust | P `third_party/signalsmith` (C++) | C++ | `audio/stretch/` | none | unit | all | ported |
| Queue, shuffle, repeat, autoplay, volume, resume | W `app/src/playback/queue/`, `app/src/state/player.ts` | yes | `core/player/`, `runtime/player/` · player bar, `ui/panel/queue.rs` | none | app, unit | all | already implemented |
| Crossfade, fades, gapless | W `app/src/playback/equalPowerFade.ts` | yes | `runtime/player/engine/fades.rs` | none | unit, app | all | already implemented |
| AutoMix: tempo, key, beats, phrases, plans, loops, overview | W `app/src/playback/automix/` | yes | `audio/analysis/`, `audio/automix/`, `runtime/player/engine/automix` · `ui/player/mix` | two ONNX models | app, unit; not judged by ear | all | ported |
| Other mix engines | Q `crates/ciel-adaptive-mix/`, `crates/earmark/`, `crates/ciel-transition-core/` | no | none | their models | none | n/a | not ported: Ciel Desktop's engine is the one kept |
| Karaoke | W `app/src/playback/karaoke/` | yes | `audio/karaoke.rs`, `runtime/player/engine/karaoke.rs` · lyrics | AI model | app, unit; model download untried | all | ported |
| Audio Pipeline, quality badge | W `app/src/shell/AudioPipelineDialog.tsx`, `QualityBadge.tsx` | yes | `ui/player/pipeline`, `badge.rs` | none | app, unit | all | ported |
| Visualizer | P `ciel-app` | yes | `audio/spectrum.rs` · none | none | unit | all | adapted: removed from the UI (Electron has none) |
| Sleep timer | W `app/src/playback/sleepTimer.ts` | yes | `runtime/player/engine/sleep.rs` · song menu | none | unit, app (menu) | all | already implemented |
| Stats for Nerds, Sync Song, Copy log | W `app/src/shell/NerdStats.tsx`, `app/src/playback/trackLog.ts` | partly | `runtime/player/tracklog.rs` · `ui/player/full/details.rs` | none | app | all | ported |
| Volume normalisation | E `src/audio.rs` | no | none | none | none | n/a | not ported |
| Skip non-music parts (SponsorBlock) | Q `app/src/playback/`; E `src/sponsorblock.rs` | no | none | SponsorBlock service | none | n/a | not ported |
| A-B loop, trim, wheel seeking, other player extras | E `src/trim.rs`, `src/ui/ab_loop.rs`, `seek_wheel.rs`, `bar_swipe.rs` | no | none | none | none | n/a | not ported |
| AirPlay, Chromecast | E `src/airplay*.rs`, `src/chromecast.rs` | no | none | receivers to test with | none | n/a | not ported |
| Song recognition | E `src/recognize/` | no | none | Shazam's unpublished service | none | n/a | not ported |

### Library, offline and sync

| Feature | Sources | Before | Rust · UI | Needs | Tests | OS | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Local Music: files, tags, artwork, import, remove | W `app/src/pages/LocalMusicPage.tsx`, `app/src/state/localMusic.ts`; Q `app/src/local/` | yes | `runtime/files.rs`, `audio/tags.rs` · `ui/pages/local.rs` | none | unit; dialogs untried | all | ported |
| Local Music by album, artist, genre | P `ciel-app/src/screens/saved/shelves.rs` | yes | none | none | none | n/a | adapted: removed, Electron has one list |
| Watching folders for new files | Q `app/src/local/local_jobs.cpp` | no | none (read when the page opens) | none | none | n/a | not ported |
| Downloads with quality, tags, lyrics, moving art; offline play | W `app/src/pages/DownloadsPage.tsx`, `desktop/src/downloads.ts`, `mediaTags.ts`; Q `app/src/offline/` | partly | `core/downloads/`, `runtime/downloading.rs` · `ui/pages/downloads` | internet | app, unit | all | ported |
| Moving the download folder, offline playlists | E `src/ui/move_downloads.rs`, `offline_playlists.rs` | no | none | none | none | n/a | not ported |
| Backup file, restore, import from other players | P `ciel-app/src/screens/backup.rs` | yes | `core/backup.rs`, `backup/players.rs` · none | none | unit | all | ported: Settings › Desktop › Backup |
| Google Drive backup | the phone's `data/backup/` | yes | `core/backup/drive.rs`, `runtime/drive.rs` · Settings › Desktop › Backup | a Google client | unit, fake server | all | ported; untried against Google |
| WebDAV, SMB, remote transfers | none of the sources has them | no | none | none | none | n/a | not applicable |
| Library sync between computers, playlist export | E `src/transfer/sync.rs`, `playlist_export.rs` | no | none | a service | none | n/a | not ported |
| Spotify transfer by forged web token | E `src/transfer/spotify.rs` | no | none (import goes through Spotify's page) | forged token | none | n/a | blocked |

### Social, devices and presence

| Feature | Sources | Before | Rust · UI | Needs | Tests | OS | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Listen Together | W `app/src/party/`, `ListenTogetherPage.tsx` | yes | `core/party/`, `runtime/party/` · `ui/pages/party` | second listener | unit; a real party opened in an earlier phase; two people untried | all | ported |
| Ciel Connect | W `desktop/src/connect/`, `shared/src/connect/protocol.ts`; Q `app/src/connect/` | yes | `core/connect/`, `runtime/connect/` · `settings/connect.rs` | phone | unit (fixed vector, stand-in phone); phone untried | all | ported |
| Ciel Link: pair with the phone and TV apps | Android `data/link/LinkHub.kt`, `LinkAuth.kt`, `LinkCrypto.kt`, `LinkSocket.kt` | no | `core/link/`, `runtime/link/` · `settings/link.rs` | phone or TV on the network | unit (Node vectors), app (stand-in TV and phone); real devices untried | all | ported |
| Control a TV, move the queue to it | Android `LinkRemote.kt` | no | `runtime/link/actions.rs` · `ui/link.rs`, Devices menu | paired TV | unit, app (stand-in); TV untried | all | ported |
| Sync liked, saved and followed with a phone or TV | Android `LibrarySync.kt` | no | `runtime/link/wire.rs` | paired device, sharing on | unit, app (stand-in) | all | adapted: no other playlists, downloads not fetched |
| Send audio files over the network | Android `LinkFiles.kt`, new `LinkInbox.kt`, `LinkWire.kt` | phone to computer | `runtime/link/inbox.rs`, `outbox.rs` · `settings/link.rs` | paired device, receiving on | unit, app (stand-in); apps compile | all | ported |
| Send audio files over Bluetooth | new: Android `LinkBluetooth.kt` | the system's own Bluetooth share | `platform/bluetooth/`, `runtime/link/lines.rs` | Bluetooth-paired device | service opens on this PC; **no file has crossed Bluetooth** | Windows; Linux type-checked only; macOS none | adapted |
| Jam rooms and their relay | E `src/jam.rs`, `server/` | no | none | that relay | none | n/a | not ported: Listen Together does this |
| Discord activity | W `app/src/playback/discordPresence.ts`, `DiscordSettingsPage.tsx` | yes | `platform/discord.rs`, `runtime/discord.rs` · `settings/discord.rs` | Discord | unit; untried | all | adapted: no card name or online status choice |
| Last.fm, ListenBrainz, Resonance, offline queue | P; E `src/lastfm.rs`, `listenbrainz.rs`, `scrobble_store.rs`; Android `ResonanceManager.kt` | yes | `core/scrobble/`, `runtime/scrobbling.rs` · `settings/scrobbling.rs` | accounts | unit (local server); real services untried | all | already implemented |
| Live listener count ping | W `app/src/playback/livePresence.ts` | yes | `core/presence.rs` | server | unit | all | already implemented |
| Replay: stats, cards, story, share | W `app/src/replay/`, `ReplayPage.tsx` | yes | `core/replay/`, `runtime/replay/` · `ui/pages/replay` | none | app, unit; save and share untried | all | adapted: no touch-and-hold in the story |
| `ciel://` and share links, invite links | W `shared/src/cielLinks.ts` | yes | `core/links.rs`, `platform/open.rs` · `ui/launch.rs` | installer for `ciel://` | unit | all | ported |
| QR and device codes | none of the sources shows one | no | none | none | none | n/a | not applicable |

### Desktop and app services

| Feature | Sources | Before | Rust · UI | Needs | Tests | OS | State |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Tray menu, close to tray, app icon choice | W `desktop/src/tray.ts`, `brandIcon.ts` | yes | `ui/tray.rs`, `app_icon.rs` | system tray | app, unit; tray icon change untried | all | ported (no Dock icon choice) |
| Taskbar player and thumbnail buttons | W `desktop/src/taskbarWidget*.ts`, `thumbar.ts` | yes | `platform/shell/` · `ui/player/taskbar.rs` | Windows | app, unit | Win | ported |
| Mini player | W `desktop/src/miniPlayer.ts` | yes | `ui/player/mini` | none | app, unit | all | ported |
| Media keys and now-playing card | W `desktop/src/main.ts`; E `src/media.rs` | yes | `platform/media.rs` · `ui/media_keys` | system service | app | all | ported |
| Keyboard shortcuts in the app | W `app/src/shell/useKeyboardShortcuts.ts` | yes | `ui/keys.rs` | none | app | all | ported |
| Global shortcuts, command palette, remappable keys | E `src/hotkeys.rs`, `ui/hotkeys.rs`, `palette.rs` | no | none | none | none | n/a | not ported |
| Notifications, open at sign-in, single copy, clipboard, file pickers | W `desktop/src/main.ts`; P `ciel-platform` | yes | `platform/notify.rs`, `startup.rs`, `one_copy.rs`, `clipboard.rs`, `folders.rs` | system | unit, live (notification) | all | already implemented |
| Window frame and buttons, full screen | W `app/src/shell/WindowControls.tsx` | yes | `ui/chrome.rs` | none | app; full-screen button untried | all | ported |
| Updater and release notes | W `desktop/src/updates.ts`, `updateRelease.ts`, `UpdateDialog.tsx` | yes | `core/updates.rs` · `ui/update.rs` | public releases | unit, live (check) | all | ported |
| Installer and uninstaller | P `installer/ciel.nsi` | yes | `xtask/src/package.rs`, `installer/ciel.nsi` | NSIS | run over an existing install | Win | already implemented |
| Song log for problems | W `app/src/playback/trackLog.ts` | yes | `runtime/player/tracklog.rs` | none | app | all | already implemented |
| AI model downloads with checksums | P `ciel-app/src/models.rs`, `screens/ai_models.rs` | yes | `runtime/models.rs` · no settings page | a release | unit; real download untried | all | adapted: fetched when needed, the settings page is gone |
| Studio playlist builder | P `ciel-app/src/screens/studio.rs`; E none | yes | `core/studio/`, `runtime/text_model.rs` · none | text model | unit | all | ported: Library › Playlist Studio |
| Settings, themes, palettes, accents, settings search | W `app/src/pages/*SettingsPage.tsx` | yes | `ui/pages/settings`, `ui/look.rs` | none | app | all | ported |
| Reduced motion, high contrast, keyboard use | W styles and `app/src/lib/motion.ts` | yes | `ui/style`, `ui/look.rs` | system setting | reduced motion and contrast not tried; no screen reader test | all | ported |
| Other languages (22) | E `src/i18n.rs`, `locales/` | no | none | translations for this UI | none | n/a | not ported: Ciel Desktop is English only |
| Privacy: history sharing, hide AI music, reset taste, clear Replay, remove downloads | W `ContentSettingsPage.tsx`, `AccountSettingsPage.tsx` | partly | `core/choices.rs`, `ai_music.rs` · `settings/content.rs` | none | app, unit | all | ported |
| AI-music detection by sound | Q `app/src/playback/slop_*.cpp` | yes | `audio/fakeprint.rs`, `runtime/ai_sound.rs`, `core/ai_music.rs` | none (7 KB of weights, built in) | unit, matched against the C++ | all | ported |
| Welcome, artist picker | W `app/src/shell/CielWelcome.tsx`, `WelcomeSteps.tsx`, `WelcomeArtists.tsx` | yes | `ui/welcome` | none | app; sign-in step untried | all | ported |
| Local HTTP API and Stream Deck plugin | Q `app/src/api/`, `plugins/streamdeck/`; E `src/remote.rs` | no | none | a local server | none | n/a | not ported: the plan rules out a local server |
| Account service (cloud worker) | Q `services/account/` | no | none | hosting | none | n/a | not applicable: server, not desktop app |
| Browser-extension page | W `app/src/pages/ExtensionPage.tsx` | no | none | a browser | none | n/a | not applicable |

## What has been checked

- `cargo xtask check` passes on Windows: tidiness, format, clippy with warnings as errors, and
  the tests (341 passed, 23 live or hardware tests ignored).
- The apps' own Kotlin link code, run on the desktop JVM, paired with this app as a phone and as
  a TV, held the line, was controlled, and passed a file each way. Bluetooth was not part of it.
- Motion was compared with the installed Ciel Desktop 2.0.6: every animation its stylesheet
  defines is now used. Icon bounce, menu closing, the artist picture's fade, the version
  sweep and the search rows' menu button were tried in the running app.
- `cargo xtask package` builds `Ciel-3.0.0-win-x64.exe` and copies the two AutoMix models beside it. A release
  build was started with a preview profile and showed Home. The installer was not run, since a
  real Ciel 2.x is installed on this computer.
- In the running app (signed out): the pages, menus and dialogs, search, playing YouTube songs,
  the full player, lyrics, queue, AutoMix overview, karaoke switch, downloads and offline
  files, a test add-on (plain files, HLS, DASH, takeover), themes and settings.
- Screens were compared with the installed Electron app and its React source. No automated
  picture comparison exists. Pictures of Ciel Desktop `dfdb167` are in git history, under
  `tests/reference-screenshots` up to 3.0.0.
- Not judged by ear: mixes, karaoke, effects, speed.
- **Needs an account, device or other system:** everything signed in (library, likes, history,
  Spotify and Canvas), Discord, real scrobbling, a phone for Connect, a phone and a TV for
  Link, a second person for Listen Together, macOS, Linux, installing over 2.x, a real update and model download.

## Source audit (Rust only)

All authored application code is Rust; the ciel.party relay in `relay/` is JavaScript. Outside it, no `.slint`, `.tsx`, `.ts`, `.jsx`, `.js`, `.css`,
`.html`, `.kt`, `.java`, `.c` or `.cpp` file is left. The other files are manifests, the NSIS
script and Linux desktop entry, GitHub YAML, licence and notice texts, and data: JSON and gz
test fixtures, symbol outlines, fonts, images and two ONNX models.

Exceptions to note:

- About 900 lines of JavaScript sit inside 13 `.rs` files as strings the WebView runs: DOM
  measurement, pointer gestures, animation steps, and the reader for Spotify's page. Dioxus
  has no Rust API for these.
- Dependencies compile C (`aws-lc-sys` for TLS, `libsqlite3-sys` for reading other players'
  libraries), so `cc` is still needed; `ort` links ONNX Runtime. None is code of ours.
- `unsafe` is denied in the workspace and allowed only on `ciel-platform`'s system bindings.

## Licences and provenance

- Ciel is GPL-3.0 (`LICENSE`).
- `ciel-audio/src/automix` (David Finnegan's AutoMix) and `analysis` (the Android app's
  analyser) stay AGPL-3.0; the licence texts are beside them.
- The time stretcher is a Rust port of Signalsmith Stretch, MIT
  (`ciel-audio/LICENSE-SIGNALSMITH`).
- Symbols come from Jetpack_SF_Symbols and SF_Symbol_Catalog, MIT
  (`ciel-ui/assets/licenses`). Apple's terms for SF Symbols apply.
- **The two SF Pro fonts in `ciel-ui/assets` are Apple's**, and Apple's licence does not allow
  shipping them on Windows or Linux. Replace them before giving the app to anyone.
- The models, Beat This! and open-unmix, are MIT (`ciel-audio/models/NOTICE.txt`). Their full
  licence texts should be added before distribution.
- The UI is ported from `Ciel-Web`; the backend comes from Ciel-PC, which followed Ciel
  Desktop 2.0.5 and the Android app. This migration copied no code from the two ZIPs.
- Packages carry the notices as `NOTICES.txt`.

## Sources, backup and what was left alone

| Archive | SHA-256 | Files |
| --- | --- | --- |
| `Ciel.zip` | `a0b79fb3caf8ce660d0ad6b5e8e9be9d0a0720ac5c2355cd266036c5ef1cc8fd` | 1280 |
| `Ciel1.zip` | `0ac71f5f64e0d106fc84089e3b5ff29fd1807137edf1093c3dc7c2b192f522f9` | 963 |

The two are different programs (Qt and egui) and share no paths. Both are in
`C:\Users\abbas\Documents\Codex\Claude` and were not changed; read-only copies are in
`.migration-source/`, which git ignores. `Ciel-Web` was not changed.

A backup from before the migration is in
`C:\Users\abbas\Ciel-backups\2026-12-22-before-dioxus`: a git bundle of every ref
(`ciel-pc-all-refs.bundle`), a patch of the Slint app's uncommitted changes and the source
audit. To go back: check out `phase-4`, or restore from the bundle.

## Next

1. Commit the branch.
2. Sign in and try what needs an account; pair a phone; listen to mixes and karaoke.
   A phone has paired by camera scan: still try control, sync, files and Bluetooth on it.
   Install and try the TV APK on a TV.
3. Decide which *not ported* features to build (`CANT_DO.md`).
4. Build and try on macOS and Linux.
5. Run the installer on a spare computer over a real Ciel 2.x.
6. Replace the fonts, then releases (every release must carry both `.onnx` files).
