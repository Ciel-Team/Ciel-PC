# Phase 5 task list

Connectors and lyrics. Each task ends with its own check, and a box is ticked once that check was done with real music. Each piece is copied from the 2.0.5 code and reads its saved samples in a test.

- [x] **Lyrics: finding them.** The eleven providers, asked all at once and answered in the chosen order; word-timed ones win. *Check:* every saved sample reads right, and each provider is asked once for real. *Genius refuses the app with a browser check, so it counts as not found.*
- [ ] **Lyrics: showing them.** Word by word, following the song, in the side panel, the full player and over a video. Duets, answering vocals, dots for the long breaks, and a click on a line goes there. *Check:* on screen with real songs, in step with the sound. *Seen on screen; nobody has listened yet.*
- [x] **Lyrics: choosing.** The provider list, Lyric Settings (order, switches, word timing, offset), Pronounce and Translate. *Check:* each one on a real song, and the settings survive a restart.
- [x] **The matcher.** Tells whether a song found elsewhere is the same recording. *Check:* 2.x's own tests.
- [x] **Apple's moving artwork and artist pictures.** *Check:* a real album and a real artist.
- [ ] **Artist signatures.** Needs the add-ons' sign-in first. *Check:* a real artist.
- [ ] **Canvas.** The short looping video behind a song. *Check:* a real song. *Ciel's own is built for the full player, but none of the songs, albums and artists tried has one. Spotify's, and the one behind the side lyrics, come with Spotify.*
- [ ] **Add-ons.** With the search choices that depend on them. *Check:* a real song from one of the owner's add-ons.
- [ ] **JioSaavn.** Left out so far: its songs only play after unlocking links it sends scrambled, which this rebuild doesn't do.
- [ ] **Spotify.** Needs the owner to sign in. *Check:* their playlists open and play.
- [ ] **Discord.** Needs the owner to connect. *Check:* the song shows on their profile.

## Left for later

- Phase 6: lyrics saved beside a download.
- Phase 7: the karaoke control.
- Phase 8: lyrics shared by a connected phone.
- macOS and Linux: protected storage and opening `ciel://` links. Only Windows has them so far.
