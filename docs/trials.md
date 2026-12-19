# Phase 0: what the trials showed

Run on 2026-12-19, on one Windows 11 PC with a fast graphics card (GeForce RTX 4070 SUPER, 260 Hz screen). Nothing has been tried on macOS or Linux.

| Trial | Result |
|---|---|
| YouTube sound | **Works, with a limit.** 17 of 20 songs, but YouTube refuses some visitors |
| Sign-in windows | **Works on Windows.** Google, Spotify and Discord all sign in and are remembered |
| The look | **Works.** Both screens drawn, moving smoothly except for two brief hitches |
| Updating | **Works with a stand-in.** Not yet tried from the real 2.0.5 |
| YouTube's anti-bot check | **Not built, on purpose** |

## YouTube sound

`cargo run --release -p trial-sound`

The Debug page's 20 songs, signed out. Each is fetched and decoded to the end, jumped to 60%, and started again.

- 17 of 20 pass. The other three are age-restricted and need a signed-in account.
- First sound after 80 to 160 ms. A jump takes 15 to 301 ms.
- It is all Rust. Neither FFmpeg nor a JavaScript engine was needed.
- **The limit:** YouTube decides per anonymous visitor. For some, every song stops after its first part, and a whole run then scores 0 of 20. In one test that was about 2 visitors in 10.
- **Not tested:** signed-in playback, and whether today's app meets the same limit. The speakers were only tried muted.

## Sign-in windows

`cargo run --release -p trial-sign-in -- google` (or `spotify`, or `discord`)

The account's owner signed in to each one. Each window was then closed and opened again.

- **Google:** YouTube Music accepted a signed request. This was the biggest unknown.
- **Spotify:** the session cookie Ciel needs was there. No Spotify request was tried with it.
- **Discord:** the account check answered 200, which means accepted.
- All three were still signed in after reopening, and none reports success while signed out.
- **Not tested:** macOS, Linux, and how long each sign-in lasts.

## The look

`cargo run --release -p trial-look` (add `-- measure` to time it)

Home and the full-screen player at 1280 × 820, built from measurements of today's app.

| | Steps a second | Slowest step | Steps over 17.5 ms |
|---|---|---|---|
| Home, background moving | 260 | 5 to 17 ms | 0 of about 1,300 |
| Player opening and closing | 253 to 272 | 33 ms | 2 of about 700 |

The target was 60. These are animation steps counted by the app, not pictures counted on the screen.

- The first opening stuttered for 59 ms. Preparing the player just after start brought that down to 33 ms.
- **Different from today:** frosted glass has no colour boost, because Slint has none. The trial also has a normal window frame, and leaves out the small moving art on cards.
- **Not tested:** moving lyrics, a full-size window, and a slower computer.

## Updating

`cargo build --release -p trial-look`, then in `trials/update`: `npm install` and `npm start`

Two installers are made with the tool and settings Ciel uses today. The old one is a stand-in with Electron's file layout. The new one is the Rust app. Both use a separate name and ID, so the real Ciel is never touched.

- The update installs silently into the same folder, removes every old file, and opens the new app.
- Windows lists one app, before and after, under one ID. The data stays untouched.
- The real app ID gives exactly the ID that Windows already knows Ciel by.
- **Two rules for the real app:** it must ship a `resources` folder, or the installer tool fails. It must also close itself after starting the installer, as today's app does, or the old copy stays open beside the new one.
- **Not tested:** updating the real 2.0.5, `ciel://` links and the desktop shortcut. These need a spare or virtual computer. The DMG, AppImage and `.deb` need a Mac and a Linux computer.

## YouTube's anti-bot check

The plan had a trial for getting past this check. It was dropped, because it means defeating a protection that YouTube put there on purpose. Switching to a new anonymous visitor to avoid the limit above is out for the same reason.

What that means: some songs that play in today's app may not play here. Signing in may help, and that still has to be tested.

## Size and memory

| | Rust trial | Today's app (2.0.3) |
|---|---|---|
| Installer | 9.3 MB | Not compared |
| Installed | 27 MB | 416 MB |
| Memory | 263 to 353 MB | Not measured |

The trial holds two screens and no features, so the finished app will be larger. An empty Slint window already used 225 MB on this PC. Start time was not measured.

## Before phase 1

1. Try playback while signed in, including an age-restricted song.
2. Update the real 2.0.5 on a spare or virtual computer.
