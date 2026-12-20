# Phase 6 task list

Downloads, local music and sound tools. Built on top of phase 5, which isn't committed yet. Each piece is copied from the 2.0.5 code; a box is ticked once its check was done.

- [x] **More kinds of file.** FLAC, MP3, WAV, AIFF, Ogg Vorbis, Ogg Opus and ALAC play, besides YouTube's Opus and AAC (`ciel-audio`, Symphonia's features). *Check:* a file of each kind decodes to sound with the right length: `CIEL_SAMPLES=<folder> cargo test -p ciel-audio every_kind -- --ignored --nocapture`. Tried on public-domain clips from Wikimedia Commons (FLAC, MP3, Vorbis; the Opus one is CC BY) and FFmpeg's test clips (AIFF, ALAC). AIFF-C with old QuickTime compression (`ima4`) doesn't play: Symphonia can't read it, and nothing today writes it.
- [x] **Reading tags.** Title, artist, album, album artist, track number, comment, length and the cover (`ciel-audio/src/tags.rs`). *Check:* a real song tagged by the port of 2.x's writer reads back (`a_download_plays_and_says_what_it_is`, live).
- [ ] **Downloads.** A song saves to `Music/Ciel/songs` as YouTube's M4A, tagged the way 2.x tags it (`ciel-core/src/downloads`). Lyrics go beside it in `Music/Ciel/lyrics` as LRC, the moving cover in `Music/Ciel/thumbnails` as "Artist - Album.mp4". The YouTube address goes in the comment tag, so Ciel knows the song again and likes, radio and history still work; 2.x's own downloads, without it, play as files. *Check:* a real song downloads, opens and its tags read back (live test). **Not yet** played with no connection in the app.
- [ ] **The Downloads page and settings.** Library → Downloads lists the files on disk and plays them. The song menu downloads, removes a download (with its lyrics, and its moving cover when no other song of the album is left) and shows it in its folder. Settings → Sound and Downloads: lyrics and moving cover on or off, Open Folder. *Check:* on screen. **Not done.**
- [ ] **Local music.** Folders picked with Windows' folder window are read, with every song in them under Library → Local Music. *Check:* a real folder. **So far** the same six clips, in one folder, are all found and named by their tags or file names with the right lengths (`CIEL_SAMPLES=<folder> cargo test -p ciel-app a_folder -- --ignored --nocapture`). Picking a folder in the app and seeing the page is still to try on screen.
- [x] **Audio Lab.** Equaliser (dynamic tone and five bands), balance, wide stage (Widen, Crossfeed, Speakers), 8D, room reverb, on the settings page. *Check:* tests that compare each filter with the formula 2.x hands the browser, and the live reverb with 2.x's recorded room.
- [x] **Exclusive output.** WASAPI exclusive on Windows (`ciel-platform/src/exclusive.rs`), falling back to normal output when the device refuses, with Audio Lab standing aside while it is on, as in 2.x. *Check:* this computer's device opened at 24-bit / 48 kHz (`opens_the_default_device`, by hand). The fall back was not seen happen.

## Left for later

- Matching recordings of today's app: the plan's check for the effects. Only the formulas are compared so far.
- Files made by the new app opening in 2.0.5: the tags are written the same way, but 2.0.5 wasn't run on one.

## Shortcuts

Each is marked `shortcut:` in the code.

- Exclusive output runs at 48 kHz, Ciel's own rate, not the song's.
- Dynamic tone is two levels where 2.x has a pad to drag.
- No quality to choose for downloads: without add-ons, every quality is YouTube's M4A.
- A moving cover is matched to songs by its file name only.
- About a third of YouTube connections get every song refused (403), playing too. Asking again on the same connection never helps. This was there before phase 6; it shows more now because a download needs the whole file.
