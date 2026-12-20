# Handoff: phases 4 to 7 are built; some checks need a signed-in account or a pair of ears

Updated 20 December 2026, for whoever picks this up next.

## Where things are

- **Local copy:** `C:\Users\abbas\Documents\Codex\Ciel-Slint`, on `main`. `C:\Users\abbas\Ciel-Slint` is an older copy: don't work there.
- **GitHub:** everything is on `main`, the only branch.
- **Today's app to copy from** is Ciel Desktop 2.0.5 (commit `dfdb167`): `C:\Users\abbas\Documents\Codex\2026-12-19\https-github-com-diimhaze-ciel-desktop\work\Ciel-Desktop\app\src`. Its files have Windows line endings, so read them with `tr -d '\r'`. The folder `C:\Users\abbas\cb-clean-20261217\Ciel-Desktop` is an **older** copy: don't copy from it.
- **The owner's rule:** finish the whole phase before stopping, then ask about the next one.

## What phase 4 added

| Part | Rust | Slint |
| --- | --- | --- |
| Album and Playlist, with today's Order, Search in album, ⋯ (play next, add to queue, share) and the playlist Share button | `screens/lists.rs` | `pages/list.slint`, `pieces/album-songs.slint` |
| Artist | `screens/artist.rs` | `pages/artist.slint` |
| Explore, Moods, See All | `screens/browse.rs`, `screens/moods.rs`, `screens/mood_art.rs`, `ciel-core/src/moods.rs` | `pages/browse.slint` |
| Library, its six sections, Not Found, Watch ("Shared song") | `screens/browse.rs`, `screens/music.rs` | `pages/library.slint` |
| Radio | `screens/radio.rs` | `pages/radio.slint` |
| Search: suggestions while typing, top results, then artists, albums, songs, playlists and videos; moods and genres before typing | `screens/search.rs` | `pages/search.slint` |
| Home: Picked for you, Recently Played, and a Moods row after the first shelf | `screens/picks.rs`, `ciel-core/src/picks.rs` | `pages/home.slint`, `pages/picks.slint` |
| Song menu: Open album, Open artist, Song Info, Share | `screens/music.rs` | `frame/menus.slint`, `frame/full-player.slint` |
| Full-screen player (F, or click the bar's artwork; Esc closes), with the music video | `screens/video.rs`, `screens/version.rs`, `player/mod.rs` (`Clock`) | `frame/full-player.slint`, `frame/full-controls.slint` |

### Music videos

A song from an album has no film, only a still of its cover. **Convert to Video** in the menu of the song playing finds its music video (`ciel-core/src/youtube/versions.rs`) and fades over at the same moment of the song (`player/engine/swap.rs`); **Convert to Audio** goes back. The film button shows only when the track is a video.

The plan left the video decoder to this phase. Windows' own decoder (Media Foundation) is used, with no FFmpeg:

1. `YouTube::video` picks YouTube's H.264 picture stream (720p first), and `YouTube::save_video` downloads it in 4 MB parts, as sound is fetched.
2. YouTube's file is split-up (fragmented) MP4, which Windows' reader won't play: it opens it and ends at once. `ciel-platform/src/remux.rs` rewrites it as one plain MP4. The pictures are copied untouched; only the index is rebuilt.
3. `ciel-platform/src/video.rs` decodes it to RGBA and seeks.
4. `screens/video.rs` follows the player's new `Clock`, which counts on between the player's 50 ms looks. A picture shows when its time comes, late ones are skipped, and it jumps when it drifts more than a second from the sound. A new song loads a new video.

Windows wouldn't fetch from YouTube by itself (refused, or empty), and the visionOS player client offers no plain 360p MP4 (format 18). Both were tried.

Windows hands over rows that are wider than the picture. `video.rs` reads both sizes; ignoring the difference slants the picture.

### Colours from the artwork

Albums, playlists and artists take their page colour from their picture (`screens/tint.rs`, `Look` and `Colors` in `tokens.slint`). Genre tiles borrow a cover from the genre's page (`screens/covers.rs`), recoloured by `Wash` in `pictures.rs`.

### Lyrics, matching and moving covers (phase 5 so far)

- `ciel-core/src/lyrics` asks the providers and reads their formats; `ciel-app/src/screens/lyrics` and `ui/lyrics` show them.
- `ciel-core/src/matching` decides whether a song found elsewhere is the same recording.
- `ciel-core/src/apple` reads Apple Music's public catalogue and artist pages, `canvas.rs` Ciel's own clips. `screens/apple.rs` decides what goes where and `screens/motion.rs` plays the clips round and round. Only what is in sight is fetched or moves.
- `docs/phase-5.md` has what is left.

### Add-ons

- `ciel-core/src/addons.rs` asks the servers, `screens/addons.rs` keeps the list and `pages/addons.slint` shows it. The list is sealed in `ciel-addons.json`, as 2.x does, since an address can hold a private token. Problems never name the address.
- No address is built in. `Online::addons` also skips the ones 2.x added by itself.
- A song from an add-on has an id starting `src:`, a file `file:`. `player/local.rs` `is_youtube` tells them apart: ask it before sending an id to YouTube or Discord.

### Phase 6: downloads, Local Music, Audio Lab, exclusive output

Committed on `main` with phase 5. `docs/phase-6.md` has what was checked and what wasn't. Settings → Appearance → Sound and Downloads opens the new page (`ui/pages/sound.slint`, `ui/pages/lab.slint`, `screens/sound.rs`); downloads and Local Music are `screens/saved/`, the effects `ciel-audio/src/lab/`, exclusive output `ciel-platform/src/exclusive.rs`.

### Phase 7: Automix and karaoke

`docs/phase-7.md` has what was checked and what wasn't.

| Part | Where |
| --- | --- |
| Finding tempo, key, beats and singing | `ciel-audio/src/analysis`, with the two models in `ciel-audio/models` |
| Choosing and playing a mix | `ciel-audio/src/automix`; time-stretching is Signalsmith's C++ in `ciel-audio/third_party` |
| Automix in the player | `player/analyser.rs`, `player/engine/automix.rs` and its folder |
| The Automix overview | `screens/mix.rs`, `ui/mix` |
| Karaoke | `ciel-audio/src/karaoke.rs`, `player/engine/karaoke.rs`, `ui/lyrics/view.slint` |

The models take hundreds of megabytes while they work, so `analysis::rest` lets go of them when no song is waiting.

## Checked

- Until 20 December `cargo xtask check` looked at an older copy of the project on the owner's computer, because the tool kept the folder it was built in. It now looks at the folder it is run in. Earlier claims that the checks passed there are not proof; `15f17cb` had two faults of style.
- `cargo xtask check` passes: format, lints, tidiness and all tests.
- Live tests, run by hand: `cargo test -p ciel-platform --test video_live -- --ignored --nocapture` and `cargo test -p ciel-core --test youtube_live -- --ignored`. Of 20 real songs, 17 played; the other 3 are age-restricted.
- On screen, signed out, with real music: Home, Search, Explore, a genre page, Moods, Radio and its stations, artist, album (About, Order, Search, menu, Shuffle), a 150-song playlist, the song menu, Song Info, the full player and two music videos. Dark for all; light, black and midnight for a few; a 760 × 560 window for Home, Radio, artist, album and the player.

## Not checked

- Anything that needs an account: the library sections, Recently Played, Like, Dislike, Add to playlist, Remove, Add to Library, mixes.
- Whether a video stays in step with its sound, by ear, through a whole song.
- Not Found: no link leads there.

## Shortcuts taken

Each is marked `shortcut:` in the code with its limit. The ones a person would notice:

- A light album cover turns the whole window light in dark mode, player bar and menus too, where today only the page does.
- The "Similar" pick card shows one picture where today has up to three.
- Auto quality for moving covers is the smallest file that is sharp, where today measures the connection.
- Lyrics use Segoe UI, since Ciel's own lyric font only exists in a web format.
- Videos play at 720p, or lower when that is all there is; there is no quality to choose yet.
- Add-ons that need 2.x's phone approval are refused, and songs sent in pieces (HLS, DASH) don't play.
- Replay is under Settings, not in Library, as in 2.x.

## Next

1. The owner signs in, tries what is under "Not checked", and approves phase 4.
2. Automix and karaoke by ear, with the sound on.
3. Phase 8 (`docs/phase-8.md`) is built: the desktop extras, sleep timer, presence, updater, Settings, Replay, Listen Together and Ciel Connect, and the AI models are now fetched from the release when first needed. Left to check with the owner: pairing their phone, a party with 2.x, and the new screens on screen.
4. Phase 9 (`docs/phase-9.md`, `docs/migration.md`) is built: the 2.1.0 exporter (uncommitted, in the Ciel-Desktop repository), the 3.0 importer, the "Bring over Ciel 2" dialog, Ciel Connect in 2.x's file, and the hand-written installer (`cargo xtask package`). Left to the owner: trying the installer over a real 2.0.5 on a spare machine, then the releases.
5. Phase 5: the Spotify import (not tried yet, see `docs/phase-5.md`), Discord (seen on their profile) and artist signatures (need 2.x's add-on sign-in).
6. Built since phase 9, not seen on screen yet: the onboarding artist picker (`ui/frame/artists.slint`, `screens/starter.rs`; the picks lead Home's recommendations until 5 songs are played); the live background now only behind the welcome screen; eased animations everywhere; Settings › AI Models (`ui/pages/ai-models.slint`, `screens/ai_models.rs`), which fetches, cancels and removes the phone's models from its `aimodels` release, checked by sum. The models do real work: SCNet stems give karaoke a better voice mask (`analysis/stems.rs`), Real-ESRGAN sharpens covers smaller than 256 px (`sharpen.rs`), and MiniLM ranks Studio's searches by meaning (`text_model.rs`). Studio (`ciel-core/src/studio`, `ui/pages/studio.slint`, `screens/studio.rs`, in the sidebar) is the phone's playlist maker; a live test made 20 songs in 2.6 s. `cargo xtask package` now puts all seven model files in `target/dist`.
7. Checked against Ciel Desktop page by page, by its own names, and filled in (not seen on screen yet):
   - **Replay cards**: "Your Replay" in Library, the moving-gradient cards of `ReplayCards.tsx`, each opening its story page (`ui/pages/replay-cards.slint`, `screens/replay_cards.rs`).
   - **Account & Integrations**: Share Listening Activity to YouTube, YouTube Premium Audio (itag 774 first), and ListenBrainz scrobbling from the phone (token checked, kept sealed; each counted Replay play is sent).
   - **Content Preference**: Hide AI music (by name, as `aiMusic.ts`), Prefer Music Only (a music video plays its catalogue song; paused in Listen Together).
   - **Playback**: Show Stats for Nerds (the stream line under the artist in the full player) and Sync Song.
   - **Settings** grouped as the desktop groups it: Accounts, General, Your Data.
   - **Ciel Connect with the phone**: the star follows both ways (`favorite`), and the phone's `addonsRequest` is answered. Discovery, pairing, encryption and the rest already matched the phone's `ConnectProtocol.kt`.
   Still missing by name: Last.fm (needs Ciel's own API key, which isn't copied from the phone build), and Lyric Sources Access, which 2.x shows only on the web.
8. The rest of that list, built and tested but not seen on screen yet:
   - Feed countries under Content Preference (`screens/countries.rs`, `feedCountries`). Home and New releases ask YouTube for those countries.
   - Full Screen Theme, Simple or Glassy, under Appearance (`fullScreenTheme`). Glassy gives the full player's round buttons frosted fills.
   - Search settings at the top of Settings (`screens/settings_search.rs`). Each row also matches the words inside it, so "equalizer" finds Sound and Downloads.
   - Audio Pipeline: click the Stats for Nerds line in the full player. It reuses the Song Info dialog, with one row for each of 2.x's five stages (`screens/pipeline.rs`).
   - Ciel Connect asks the phone for lyrics first, waiting up to 12 s (`lyricsRequest`/`lyrics`). Addon requests that are refused (401/403/429/5xx) go through a connected phone that has the same addon and allows relaying (`addonRelayRequest`/`addonRelayResponse`, `screens/connect/phone.rs`). Neither has been tried against a real phone.
   - Settings set from these pages are now written to disk at once (`Online::keep`). Before, Content Preference and ListenBrainz only stayed in memory until something else saved.
9. Icons bounce as 2.x's SymbolIcon does (`ui/pieces/symbol.slint`, curve in `Motion.bounce-at`): when they appear, when their button is clicked, and when they change (a star filling in, a sidebar page chosen). Play, pause, skip, more and the chevrons stay still; reduced motion stills them all. The whole symbol bounces, where 2.x lifts each layer 50 ms apart. Used in IconButton, the sidebar, menus and setting rows. Not seen on screen.
10. Stress: `ciel-core/src/stress.rs` damages the real YouTube and lyrics replies in `tests/fixtures` thousands of ways and gives them to every reader. It also covers phone messages, 2.x exports, settings files, the downloads tagger (`downloads/mp4.rs`) and the video remuxer (`remux/tests/stress.rs`). Fixed what it found: 64-bit box sizes wrapping past the bounds checks in both MP4 readers; a short duration header; an overflowing timescale; a video whose fragment claimed billions of empty samples, which froze the remuxer (empty samples are now refused, and real music videos still pass); and reversed syllable numbers from a phone. The live tests against real servers pass, and the app ran 90 s without a problem. Not run: the two tests that play through the speakers, and the sample-folder tests.
