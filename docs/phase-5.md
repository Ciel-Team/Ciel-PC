# Phase 5 task list

Connectors and lyrics. Each task ends with its own check, and a box is ticked once that check was done with real music. Each piece is copied from the 2.0.5 code and reads its saved samples in a test.

- [x] **Lyrics: finding them.** The eleven providers, asked all at once and answered in the chosen order; word-timed ones win. *Check:* every saved sample reads right, and each provider is asked once for real. *Genius refuses the app with a browser check, so it counts as not found.*
- [ ] **Lyrics: showing them.** Word by word, following the song, in the side panel, the full player and over a video. Duets, answering vocals, dots for the long breaks, and a click on a line goes there. *Check:* on screen with real songs, in step with the sound. *Seen on screen; nobody has listened yet.*
- [x] **Lyrics: choosing.** The provider list, Lyric Settings (order, switches, word timing, offset), Pronounce and Translate. *Check:* each one on a real song, and the settings survive a restart.
- [x] **The matcher.** Tells whether a song found elsewhere is the same recording. *Check:* 2.x's own tests.
- [x] **Apple's moving artwork and artist pictures.** *Check:* a real album and a real artist.
- [ ] **Artist signatures.** Needs 2.x's add-on sign-in, which isn't built. *Check:* a real artist.
- [ ] **Canvas.** The short looping video behind a song. *Check:* a real song. *Ciel's own is built for the full player, but none of the songs, albums and artists tried has one. Spotify's, and the one behind the side lyrics, come with Spotify.*
- [x] **Searching YouTube itself.** Beside YouTube Music, under the search field. *Check:* a real video plays.
- [x] **Add-ons.** Search → Addons searches the servers the owner adds by address, and plays their songs. None come with Ciel: the addresses 2.x adds by itself are left out, also from a list it saved. *Check:* real, free songs from the Internet Archive, through a test add-on on this computer. *Left out: add-ons that ask for Ciel's phone approval, songs sent in pieces (HLS, DASH), downloading from add-ons, and playing YouTube Music's songs from them.*
- [ ] **JioSaavn.** Left out so far: its songs only play after unlocking links it sends scrambled, which this rebuild doesn't do.
- [x] **Spotify.** Needs the owner to sign in. *Check:* their playlists open and play. *Built as Ciel for Android does it: the owner signs in on Spotify’s own page, and that page, open out of sight, reads the playlists. Ciel never copies 2.x’s signing code, which goes out of date and gets round a check of Spotify’s. Two real public playlists opened, were matched and one played. The owner signed in and confirmed that their playlists open and play. Not tried yet: the import, which writes to YouTube Music. Spotify’s Canvas isn’t built. Spotify’s terms don’t allow this kind of reading, as with 2.x.*
- [ ] **Discord.** Needs the owner to connect. *Check:* the song shows on their profile.

## Left for later

- Phase 6: lyrics saved beside a download.
- Phase 7: the karaoke control.
- Phase 8: lyrics shared by a connected phone.
- macOS and Linux: protected storage and opening `ciel://` links. Only Windows has them so far.
