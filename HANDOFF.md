# Handoff: phase 4, finished except for what needs a signed-in account

Updated 19 December 2026, for whoever picks this up next.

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

## Checked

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
- Photos on the pick cards hold still; Apple's moving covers come in phase 5. Moods and stations move as today.
- Videos play at 720p, or lower when that is all there is; choosing the quality comes with phase 6's settings. The lyrics open in the full player but say they come in phase 5.
- Search covers YouTube Music only; the other scopes come with addons.
- Library leaves out Downloads and Local Music (phase 6) and Replay (phase 8).

## Next

1. The owner signs in, tries what is under "Not checked", and approves phase 4.
2. Then ask about phase 5.
