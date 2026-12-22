# Progress

What this branch adds on top of `main` (20b22f2), and how far each part is checked.

## Fixed

| Fault | Where |
| --- | --- |
| An MP3's lead-in was cut twice, losing the first sound of the song | `ciel-audio/src/decode.rs` |
| A preview profile of an installed copy opened the real Music/Ciel folder | `ciel-core/src/identity.rs` |
| Previous on a restored, not yet loaded song played nothing | `ciel-app/src/player/engine.rs` |
| "Sleep after this song" started the next song anyway | `ciel-app/src/player/engine/fades.rs` |

## Added

| Feature | Where to find it |
| --- | --- |
| Open at sign-in, notification for a new song | Settings, Desktop |
| Last.fm and Resonance, beside ListenBrainz; plays made offline are sent later | Settings, Account & Integrations |
| Speed (0.5 to 2 times), pitch (12 semitones either way), keep pitch | Settings, Sound and Downloads |
| Visualizer: bars along the bottom of the full-screen player, off at first | Settings, Appearance |
| Gapless playback with crossfade and AutoMix off | Plays by itself |
| Local Music by album, artist and genre, and Recently Added | Library, Local Music |
| Linux: keys in the Secret Service, folder chooser (`zenity`), tarball from `cargo xtask package` | |
| Media keys and now-playing card on macOS and Linux | |

## Building

- `cargo xtask check` runs every check; `cargo xtask package` builds a release.
- Last.fm uses `LASTFM_API_KEY` and `LASTFM_SECRET` when they are set at build time. Neither is
  in the repository. Without them, the listener types their own on the account page.

## Not done, or not checked

- Nothing had been built or run on macOS or Linux when this was written. Only `ciel-platform` is type-checked for
  them (for macOS with the notification library set aside, since its C part needs a Mac); the
  app itself has not been compiled for either.
- Linux has no YouTube sign-in window, tray, taskbar player, mini player or exclusive output.
- Last.fm, ListenBrainz and Resonance are tested against a server on this computer, not the
  real services.
- Gapless playback and "sleep after this song" were run on this computer with short silent
  files: songs joined by themselves, also after a skip and a seek. Neither they nor speed and
  pitch have been judged by ear.
- The new settings rows, Local Music pages and the visualizer were looked at as off-screen
  pictures (`ciel --shoot`); nothing was clicked through by hand, and the visualizer was fed
  made-up levels.
- WAV files are listed by file name: the decoding library (symphonia 0.6.1) reads their tags and
  then drops them, so they appear under no album or genre.
- Not built: Chromecast, AirPlay, Apple Music and Qobuz playback. The last two would only ever
  be an interface over the listener's own subscription through official routes; no stream is
  decrypted.
