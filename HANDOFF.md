# Handoff: phase 4, where it stands

Updated 19 December 2026, for whoever picks this up next.

## Where things are

- **Local copy:** `C:\Users\abbas\Ciel-Slint`, on the branch `phase-4`, made from `phase-3`. Everything below is committed and pushed to `origin/phase-4`.
- **Open pull requests:** [#1 Phase 2](https://github.com/diimhaze/Ciel-Slint/pull/1) and [#2 Phase 3](https://github.com/diimhaze/Ciel-Slint/pull/2). CI passes on both, and the owner approved phase 3 on 19 December. Neither is merged. #2 builds on #1. No pull request for phase 4 yet.
- **Today's app to copy from** is Ciel Desktop 2.0.5 (commit `dfdb167`), which the reference pictures show: `C:\Users\abbas\Documents\Codex\2026-12-19\https-github-com-diimhaze-ciel-desktop\work\Ciel-Desktop\app\src`. The folder `C:\Users\abbas\cb-clean-20261217\Ciel-Desktop` is an **older** copy: don't copy from it. The Album, Playlist and Artist pages were first copied from that older copy, so check them against 2.0.5 (see below).
- **The owner's rule:** finish the whole phase before stopping, then ask about the next one.

## Done in phase 4 so far

Every page loads when its address comes up: `screens/pages.rs` calls each page's `show` from `arrive()`, on open and on back.

| Page | Rust | Slint | Commit |
| --- | --- | --- | --- |
| Album and Playlist | `screens/lists.rs` | `pages/list.slint`, `pieces/album-songs.slint` | `1aa6915`, `bc351c1` |
| Artist | `screens/artist.rs` | `pages/artist.slint` | `dfac12a` |
| Explore, Moods, See All (`/browse/ID?params=P`) | `screens/browse.rs`, `screens/moods.rs`, `screens/mood_art.rs`, `ciel-core/src/moods.rs` | `pages/browse.slint` | `91f183a` |
| Library and its six sections, Not Found | `screens/browse.rs` | `pages/library.slint`, `pages/browse.slint` | `eab1025` |
| Radio | `screens/radio.rs` | `pages/radio.slint` | `5e793ab` |

Other changes along the way:

- `Queue::shuffle_list` in `ciel-core`, with a test.
- `ciel-core/src/moods.rs`: the 28 moods from 2.0.5, the seven suggested for the hour and activity, and `mix()`, which plays three playlists that suit a mood. Tests are in `ciel-core/tests/moods.rs`.
- `ciel-platform::windows::local_time()` reads the clock for the moods.
- `pages::page()` keeps a See All link's `params` in the address (`/browse/ID?params=P`).
- Shelves gain a `hero` layout (Explore's first six releases at 220 px) and `as-list` with `picked(i)`, so a shelf's cards can play instead of opening.
- `SearchField` in `pages/search.slint` is shared: Search and Radio both use it.
- The activity menu on Moods is a `MenuLayer` menu named `activity`.

## Checked

- `cargo xtask check` passes after every commit: format, lints, tidiness, all tests.
- In the real window: Album (matches `album.jpg`, a row plays), Playlist (matches `playlist.jpg`), Artist (matches `artist.jpg`; Top Songs leads to the full list), and the top of Explore (big release cards, then shelves).

## Not checked yet

- On screen: Moods, the mood mixes, See All grids, Explore's moods-and-genres row, Library, the library sections and their loading more, Radio, and Not Found. The owner had the test window in front, so it couldn't be driven, and a build can't replace `ciel.exe` while that copy is open.
- Album's Play, Shuffle and Add to Library buttons; a long playlist loading more as it scrolls.
- Light mode and narrow windows.

## Known gaps and rough edges

- **Compare with 2.0.5:** its album header has Order, Search-in-album and ⋯ (play next, add to queue, download, share) on the right. Its playlist header has a Share button. Neither is built yet.
- Mood tiles hold still. 2.0.5 animates them; that comes with phase 5's motion.
- Moods never suggests Summer, and mood mixes and Explore use one country, because Ciel-Slint doesn't keep the feed countries yet.
- Explore's genre cards are plain colour. 2.0.5 borrows a picture from each genre's page.
- Radio leaves out recent stations, country chart stations and Replay seeds (they need the radio history and Ciel's chart service).
- Library leaves out Downloads and Local Music (phase 6) and Replay (phase 8).
- MORE on a long album description grows upward into the header. Going from one album straight to another keeps the scroll position.

## How to try it

```
cargo run -p ciel-app -- https://ciel.party/browse/MPREb_b9Yfli6Cg79
```

Links must be `https://ciel.party/browse/<id>`: MPREb_ opens an album, VL a playlist, UC an artist. Other pages open from the sidebar. To close only the test copy before building:

```
Get-Process ciel | Where-Object { $_.Path -like '*\Ciel-Slint\target\*' } | Stop-Process -Force
```

## Next, in order

1. **Search:** suggestions while typing, then top result, songs, artists, albums, playlists and videos (`SearchPage.tsx`; the core has `suggestions` and `search`).
2. **The rest of Home:** the Moods shelf and whatever else `HomePage.tsx` adds on top of YouTube's shelves.
3. **The song menu:** go to album, go to artist, share and the rest (`TrackMenu.tsx`).
4. **Full-screen player and song info** with the F key.
5. **Watch,** with Media Foundation first.
6. Check every page on screen, tick `docs/phase-4.md`, then ask the owner to approve phase 4 and ask about phase 5.
