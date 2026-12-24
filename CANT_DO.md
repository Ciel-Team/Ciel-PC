# What I couldn't do, and why

As of 23 December 2026. The full feature table, with source files, is in `HANDOFF.md`.

## Won't build: it means getting around a protection

| What | Why |
| --- | --- |
| Apple Music playback | The old Qt code decrypts Widevine streams using a token lifted from music.apple.com. A subscription covers Apple's own player, not decrypting its streams. The catalogue, artist art and moving covers work. |
| Qobuz playback | Needs secrets scraped from Qobuz's web player, then stream decryption. |
| JioSaavn | Its song links are scrambled (DES) and have to be unscrambled. |
| Age-restricted songs, Premium 256 kbps | Needs YouTube's anti-bot token and signature solving. The "Premium audio" switch is there but changes nothing. |
| Spotify playlist transfer by forged token | Ciel reads Spotify's own page instead. |
| Spotify's own audio | It is DRM protected. Ciel reads your lists from Spotify and plays each song from YouTube Music, so when YouTube Music refuses searches, unmatched songs wait. |
| AI upscaling of the Spotify Canvas | It is a video, and the model works in 128-pixel tiles: far too slow for every frame. The Canvas is sharpened with a light filter instead. |

A real MusicKit player or Qobuz partner credentials would be the proper route. Neither is built.

## Not done yet: possible, but I didn't build it

These are in `Ciel.zip` or `Ciel1.zip` but not in your Electron app. **Tell me which you want.**

- AirPlay and Chromecast (you asked for the phone and TV apps instead)
- On-device and account lyrics translation (only Google translation works)
- Languages beyond the 20 the computer has (the phone is English only)
- SponsorBlock (skip non-music parts)
- A-B loop, trimming, wheel seeking and the egui app's other player extras
- Global shortcuts, command palette, remappable keys
- Volume normalisation
- Song recognition
- Watching folders for new local files
- Moving the download folder, offline playlists
- Library sync between computers, playlist export
- Jam rooms (Listen Together covers this)
- Local HTTP API and the Stream Deck plugin (your plan ruled out a local server)
- The other mix engines (adaptive mix, earmark)
- Script modules as a second plug-in system
- Entering an add-on's phone pairing code

## Phone and TV (Ciel Link)

- **The phone app has had little use on a real phone, and the TV app none on a TV.** They compile
  and pass their unit tests.
- **Scanning with the camera opens the released app only.** A locally built one needs
  ciel.party added under "Open by default", because the site vouches for the release signature.
- **A scanned or typed code is weaker than comparing codes.** Someone already intercepting your
  Wi-Fi at the moment of pairing could get in. The Pair button doesn't have this gap.
- **No TV was paired.** One phone paired by camera scan; control, sync and file sharing haven't
  been tried on it.
- **Nothing has crossed Bluetooth yet.** There is no Bluetooth code for macOS; the Linux code
  only type-checks.
- **Away from home** (`link.ciel.party`, `relay/`): remote control and library sync only. Files
  and Ciel Connect need the same network, and the computer can't control a phone or TV that is
  away. It hasn't been tried from a phone on mobile data.
- **Sync** covers liked songs, saved items and followed artists. Other playlists don't go
  across, and downloads aren't fetched by themselves.
- **From a TV** you can only send the song that is playing, and only if it is saved on the TV.
- **Tint icons** is on the phone and the computer only. The TV has no accent setting to tint with.
- **Android 9 and older** can receive files only if Ciel already has storage access.

## Home and Explore, compared with the phone

They follow the Android app now. These parts of it are not there:

- Songs you disliked and fan uploads are not filtered out of the history shelves.
- A filtered Home (Relax, Workout…) has no add-on rows.
- YouTube Music refuses searches from a connection that sends many at once. The chart shelves
  need about fifty a day, so they are asked two at a time and kept; while refused, the last
  charts are shown.

## Android tidy-up

Almost nothing is copied twice and no other languages are left. But three files are each one huge
function or class (`PlaybackService` about 8,500 lines, `CielApp` 4,900, `SettingsScreen`
2,500). Splitting them safely means retesting every screen, so I didn't.

## Library and other screens, compared with the phone

The phone has these and the computer doesn't:

- Library: Subscriptions and Podcasts, Cached songs, WebDAV and SMB folders, pinning playlists,
  reordering the songs of a playlist kept on the computer.
- Signed out, Dislike stays off (the phone records it as taste; the computer has no such store).
- A phone backup restored on the computer brings the listening history, not the playlists the
  phone kept.
- Importing a Spotify playlist by pasting its link. Library › Spotify imports the signed-in
  account's own.
- Studio: More like this, Less like this, and the new-to-you, underground and energy controls.
- Google Drive backup runs when you press Back Up, not on a schedule, and the computer doesn't
  add the phone's listening to Wrapped until you restore it. It needs a Google "Desktop app"
  client in the phone's Google Cloud project, and hasn't been tried against real Google.
- Song recognition, lyrics translation, volume normalisation and skipping silence.
- A model download started in Settings can't be cancelled.
- Reset Ciel doesn't delete your YouTube Music watch history; the phone's reset does.

## Not ported from the Electron screen

- **Link chips in descriptions** (`DescriptionText.tsx`): web links in an artist's or album's
  text stay plain text.

## Gone from the screen since the Slint version

You asked for the Electron app's UI, and it has none of these. The code underneath is still
there, so each can get a screen again.

- Speed, pitch and keep-pitch controls (a value saved earlier still applies)
- The visualizer
- Local Music by album, artist and genre

## Smaller differences from Electron

- HLS and DASH add-on songs download completely before playing; MPEG-TS pieces don't play.
- Discord: no choice of card name or online status.
- macOS: no Dock icon choice.
- Wrapped story: no touch-and-hold to pause.
- The lossless badge's settling flourish is missing.
- Exclusive output always runs at 48 kHz.
- Spotify doesn't work on Linux.
- Linux needs glibc 2.38 (Ubuntu 24.04 or newer): ONNX Runtime's prebuilt library won't link
  on older ones.
- Linux's tray icon opens a menu, not the card: it reports no clicks.

## Couldn't test here

- **Anything signed in:** library, likes, history, add to playlist, Spotify pages, import and
  Canvas. The test copy was signed out and I don't type passwords.
- **A phone:** Ciel Connect and Ciel Link. **A TV:** Ciel Link. **A second person:** Listen
  Together.
- **Discord, Last.fm, ListenBrainz, Resonance** with the real services.
- **By ear:** mixes, karaoke, effects.
- **macOS and Linux:** never run on a real computer.
- **Intel Macs:** can't be built. ONNX Runtime has no ready-made library for them, so it
  would have to be built from source, loaded at run time, or left out with the AI features.
- **Apple Silicon Macs:** no download yet. GitHub has not given `diimhaze/Ciel-PC` a Mac
  machine; the twin copy gets one, so Mac errors show in its checks.
- **Installer:** its shortcuts carry no Windows app ID, so notifications may not show, and it
  doesn't check for the WebView2 runtime.
- **Updater and model downloads:** not yet tried against a published release.
- Opening a chosen exclusive device, the full-screen window button, the tray icon change,
  Local Music's import and delete dialogs, saving a Wrapped story.

## Needs you before sharing the app

- **Google Drive:** in the Google Cloud project that holds the phone app's sign-in, create an
  OAuth client of type "Desktop app". Add its ID and secret as the repository secrets
  `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`, or type them into Settings › Desktop › Backup.
- **Fonts:** the embedded SF Pro fonts are Apple's and can't be shipped on Windows or Linux.
- **Model licences:** add the full MIT texts for Beat This! and open-unmix.
- **Wrapped and Local Music from 2.x** need a Ciel 2.1.0 that writes them out. That exporter is
  uncommitted in Ciel-Desktop and unreleased.
- **Privacy:** every push here is copied to `Ciel-Team/Ciel-PC`, so both repositories need
  to be private. A private repository also breaks the updater and some model downloads.
