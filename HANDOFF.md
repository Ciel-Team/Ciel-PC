# Handoff: phase 4, where it stands

Written 19 December 2026, for whoever picks this up next.

## Where things are

- **Local copy:** `C:\Users\abbas\Ciel-Slint`, on the branch `phase-4`, made from `phase-3`.
- **Nothing is committed or pushed yet.** Everything below exists only as changes in that folder.
- **Open pull requests:** [#1 Phase 2](https://github.com/diimhaze/Ciel-Slint/pull/1) and [#2 Phase 3](https://github.com/diimhaze/Ciel-Slint/pull/2). CI passes on both, and the owner approved phase 3 on 19 December. Neither is merged. #2 builds on #1.
- **An earlier attempt at phase 4** was made in another session, but it was never pushed and isn't on this PC. This one started fresh.
- **Today's app**, to copy from, is at `C:\Users\abbas\cb-clean-20261217\Ciel-Desktop` (TypeScript, in `app/src`). Its album page is `app/src/pages/AlbumPage.tsx`, with `components/music/DetailHeader.tsx` and `TrackList.tsx`.

## What was done in this session

1. Cloned the repo over HTTPS. Cloning with gh over SSH fails on this PC with a host key error.
2. Wrote the phase 4 task list in [docs/phase-4.md](docs/phase-4.md).
3. Built the **Album** page:
   - `crates/ciel-app/src/screens/lists.rs` loads an album when the page address is `/album/<id>`. It ignores late answers, credits the album's artist and cover to songs that lack them, and plays, shuffles or saves the album. It has one test.
   - `crates/ciel-app/src/screens/pages.rs` calls `Lists::show` on every page change (open and back). Its `shelf()` is now `pub(super)`.
   - `crates/ciel-app/ui/state.slint` gains `Named`, `ListInfo` and the global `Lists`.
   - `crates/ciel-app/ui/pages/album.slint` holds the header (cover with its glow, title, artist links, details, description with MORE, Shuffle, the Play pill and Add to Library), the footer and the "More by" shelves.
   - `crates/ciel-app/ui/pieces/album-songs.slint` draws the numbered song rows: playing bars on the current one, play or pause and ⋯ on hover.
   - `crates/ciel-app/ui/app.slint` shows `Album` for any address starting with `/album/`.
   - New tokens: `Colors.radiosity`, `shelf`, `pill`, `on-pill`. `Fonts.large-title`, `large-title-bold`, `body-tall`. Album sizes in `ui/pages/tokens.slint`.
   - New icon `assets/icons/plus.svg`, as `Icons.plus`.
   - `PlayingBars` gains `plate` (off draws the bars without their dark backing).
4. Added `Queue::shuffle_list` to `ciel-core` (shuffle on, start at a random song, as today's `shuffleList`), with a test in `tests/queue.rs`.

## Checked

- `cargo xtask check` passes: format, lints, tidiness, all tests.
- In the real window, on "OK Computer OKNOTOK", side by side with `tests/reference-screenshots/dark/album.jpg`: the layout matches. Clicking song 2 played it from the album, with bars and highlight on its row.

## Not checked yet

- The Play, Shuffle and Add to Library buttons, and the "More by" shelves (they need scrolling, which can't be done from the background).
- Light mode, and narrow windows (below 1024 px the cover shrinks to 220 px).

## Known rough edges

- Expanding a long description with MORE lets it grow upward into the header.
- Going from one album straight to another keeps the scroll position and the MORE state, because the same page stays on screen.
- Today's album header also has sort, search and ⋯ buttons on the right (they show in `album.jpg`). They aren't in today's `AlbumPage.tsx`, so they were left out for now.
- Add to Library only shows when signed in. Today's app also keeps a local library for signed-out users. That isn't built in Rust yet.

## How to try it

```
cargo run -p ciel-app -- https://ciel.party/browse/MPREb_b9Yfli6Cg79
```

`ciel://album/...` links don't open pages. Use the `https://ciel.party/browse/<id>` form.

## Next

1. Check the unchecked album buttons, then tick **Album** in `docs/phase-4.md`.
2. Commit, then do **Playlist**. It reuses the same header and `Lists` state. Its rows show artwork, artist and album (today's `TrackList` "playlist" variant: 54 px rows, four columns). It loads more with `YouTube::more_tracks` as it scrolls. The core already has `YouTube::playlist`.
3. Then follow the order in `docs/phase-4.md`.
