# Handoff: phase 4, built and waiting for its check

Updated 19 December 2026, for whoever picks this up next.

## Where things are

- **Local copy:** `C:\Users\abbas\Ciel-Slint`, on the branch `phase-4`, made from `phase-3`. Everything below is committed and pushed to `origin/phase-4`.
- **Open pull requests:** [#1 Phase 2](https://github.com/diimhaze/Ciel-Slint/pull/1) and [#2 Phase 3](https://github.com/diimhaze/Ciel-Slint/pull/2). Neither is merged. No pull request for phase 4 yet: ask the owner first.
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
| Full-screen player (F, or click the bar's artwork; Esc closes), with the music video | `screens/video.rs`, `player/mod.rs` (`Clock`) | `frame/full-player.slint` |

### Music videos

The plan left the video decoder to this phase. Windows' own decoder (Media Foundation) is used, with no FFmpeg:

1. `YouTube::video` picks YouTube's H.264 picture stream (480p first), and `YouTube::save_video` downloads it in 4 MB parts, as sound is fetched.
2. YouTube's file is split-up (fragmented) MP4, which Windows' reader won't play: it opens it and ends at once. `ciel-platform/src/remux.rs` rewrites it as one plain MP4. The pictures are copied untouched; only the index is rebuilt.
3. `ciel-platform/src/video.rs` decodes it to RGBA and seeks.
4. `screens/video.rs` follows the player's new `Clock`, which counts on between the player's 50 ms looks. A picture shows when its time comes, late ones are skipped, and it jumps when it drifts more than a second from the sound. A new song loads a new video.

Windows wouldn't fetch from YouTube by itself (refused, or empty), and the visionOS player client offers no plain 360p MP4 (format 18). Both were tried.

## Checked

- `cargo xtask check` passes after every commit: format, lints, tidiness and all tests.
- New tests: moods, picks, album order and search, the MP4 rewrite (a small made-up file), station art, See All addresses, radio grouping, the artist's latest release.
- Live tests, run by hand: `cargo test -p ciel-platform --test video_live -- --ignored --nocapture` downloads, rewrites and decodes a real music video (854×480; seeking to 60 s lands at 58.8 s, the nearest key frame). `cargo test -p ciel-core --test youtube_live -- --ignored` includes the video stream.
- On screen, early in the phase: Album, Playlist and Artist against their pictures, and the top of Explore.

## Not checked on screen yet

The owner had the test window (`target\debug\ciel.exe`) open the whole time. A build can't replace it, and Ciel keeps to one copy, so a second build hands over to it. A second copy would also share its profile folder. So nothing after Artist has been seen running:

- Search, Home's picks, Recently Played and Moods row, Explore's lower part, Moods, See All, Library and its sections, Radio, Not Found, Watch.
- The song menu's new rows, Song Info, the full-screen player and the music video inside it.
- Album Play, Shuffle, Add to Library, Order, Search and ⋯; the playlist Share button; a long playlist loading more.
- Light mode and narrow windows.

Next session: close only the test copy, run it, and go through `docs/phase-4.md` with the reference pictures.

```
Get-Process ciel | Where-Object { $_.Path -like '*\Ciel-Slint\target\*' } | Stop-Process -Force
cargo run -p ciel-app
```

## Shortcuts taken, each marked `shortcut:` in the code

- Mood tiles, pick cards and station art hold still; 2.0.5 animates them (phase 5 motion). An artist collage shows one picture.
- Moods never suggests Summer, and moods, Explore and Home use one country, because the feed countries aren't kept yet.
- Explore's genre cards are plain colour; 2.0.5 borrows a picture from each genre's page.
- Radio leaves out recent stations, country chart stations and Replay seeds.
- Library leaves out Downloads and Local Music (phase 6) and Replay (phase 8). The album ⋯ menu has no Download yet (phase 6).
- Search covers YouTube Music only; the YouTube, JioSaavn and addon scopes come with addons.
- Song Info lists what Ciel holds (album, duration, explicit, video id); views, likes, release date and credits need a lookup.
- Share copies a plain ciel.party link, without today's preview card. It copies through a hidden text field.
- The video plays in the artwork's square of the full player, at 480p. There is no lyrics column or window full screen there yet (phase 5).

## Next

1. The on-screen check above, fixing what it finds, then tick `docs/phase-4.md`.
2. Ask the owner to use it as their daily player and approve phase 4. Ask before opening its pull request.
3. Then ask about phase 5.
