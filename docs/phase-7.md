# Phase 7 task list

Automix and karaoke. Each piece is copied from the 2.0.5 code, with Ciel Android's analyser in place of Essentia; a box is ticked once its check was done.

- [x] **The analyser.** Android's C++ in Rust (`ciel-audio/src/analysis`): tempo, key, energy, phrases, intro and outro. *Check:* `cargo run -p trial-parity --release -- <song file or YouTube id>...` compares every number with Android's own C++ built beside it. On three real songs, every number is the same.
- [x] **The two AI models**, the same files as Android's: `beat_this_final0_q8.onnx` finds beats and `vocals_umxhq_int8.onnx` finds singing (`ciel-audio/models`).
- [x] **The four mixes** of 2.x (`ciel-audio/src/automix`): the loop mix, the beat-matched blend, the filter mix and the plain crossfade. *Check:* tests measure beats within 10 ms, also for a second mix in a row.
- [x] **Loops never repeat a sung word.** The songs' timed lyrics say where the singing is (`player/engine/automix/prepare.rs`); the vocal model does when there are none. A music video never loops, as in 2.x.
- [x] **Automix in the player.** It looks at the playing song and the next one, keeps the result on disk (`automix` in the profile) and plays the mix. The coming mix shows as a mark on the seek bar; the full player says "Mixing" while two songs are heard. Switching Automix off, singing along or changing the next song leaves the mix. *Check:* on screen, a real pair ("Blinding Lights" into "Starboy") mixed over 16 and then 8 bars; singing along and switching off were each tried in the middle of a mix. Changing the next song during one was not.
- [x] **Blend Length**, 4 to 32 bars, under Crossfade in Up Next's menu. *Check:* on screen.
- [x] **The Automix overview**, in the song menu and behind "Mixing" (`screens/mix.rs`, `ui/mix`). *Check:* on screen, before, during and after a mix.
- [x] **Karaoke.** The microphone under lyrics that are timed word by word turns the vocals down, with a slider for how much is left (`ciel-audio/src/karaoke.rs`). Automix and crossfade wait meanwhile. *Check:* the cut gives the numbers recorded for 2.x and Android; on screen it starts within about two seconds.
- [x] **The memory warning** before Automix is turned on. *Check:* measured on this computer, 0.5 GB before, 1.7 GB while two songs were studied (about five seconds each), then 0.55 to 0.65 GB: the models are let go of when no song is waiting.

## Not checked

- Anything by ear: every try on screen was at volume 0. How a mix and Karaoke sound is for a person to judge.
- The same pairs side by side in 2.0.5. The rules are copied and tested, but 2.0.5 was not run next to it.
- The loop mix and the filter mix with real songs on screen; only their tests ran.

## Different from 2.x

- The key shown can differ, since Android's analyser replaces Essentia.
- The plan's worry about confidence scales: Android's 0.35 to 0.95 is mapped onto the desktop's scale before the mixing limits look at it (`automix/track.rs`), so a beat Android trusts from 0.55 lands at 0.33.

## Shortcuts

Each is marked `shortcut:` in the code.

- Karaoke's delay is counted from the moment it is switched on, not from when the speaker takes it.
