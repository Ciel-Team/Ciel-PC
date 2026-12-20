# AutoMix

This folder is Ciel Desktop's DJ engine (`app/src/playback/automix`) in Rust. It comes from
**AutoMix** (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan,
licensed under the GNU Affero General Public License v3.0 (`LICENSE-AGPL`). Ciel is
GPL-3.0; GPLv3 section 13 permits combining it with AGPLv3 code, and the files here stay
under the AGPL.

What changed from Ciel Desktop:

- **Essentia is gone.** Ciel Android's analyser (`../analysis`) gives the beats the grids are
  fitted to and the key. Its beat confidence (0 to 1) stands where Essentia's (over 3.5)
  did, so the mixing limits (`MIN_GRID_CONFIDENCE`) need checking against real pairs.
- **No Web Audio.** The scheduler's decisions (`plan.rs`, `loops.rs`) are plain functions
  of each song's own seconds, and `blend.rs` plays them sample by sample in the mixer, so the
  servo that held an `<audio>` element on its timeline isn't needed.
