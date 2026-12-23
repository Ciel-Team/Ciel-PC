# Ciel

A music player for Windows, macOS and Linux, written in Rust. It is the desktop companion of
[Ciel for Android and Android TV](https://github.com/diimhaze/Ciel).

- Home, Explore, Radio, Search and your Library, with or without a YouTube Music sign-in.
- Lyrics, karaoke, mixes between songs and audio effects.
- Playlist Studio and the Year by Year game.
- AI music marked with a badge, by its label, its name or its sound, and hidden if you like.
- Downloads and your own music files.
- Wrapped: what you listened to, as stories and cards, to share as a picture or a GIF.
- Listen Together with friends using a party code.
- Pair with the phone: control either one from the other and send files between them.
- Bring in Spotify playlists and libraries from other players.
- Back up to a file or to Google Drive.

It is tested on Windows. The macOS (Apple silicon and Intel) and Linux versions are built from
the same code but have not been tried on real machines yet. What is missing compared with the
phone app is listed in [CANT_DO.md](CANT_DO.md).

## Get Ciel

Download the file for your system from [Releases](https://github.com/diimhaze/Ciel-PC/releases).

## Build from source

You need the latest stable Rust.

```sh
git clone https://github.com/diimhaze/Ciel-PC.git
cd Ciel-PC
cargo run --release -p ciel-ui   # build and start
cargo xtask check                # formatting, lints and tests
cargo xtask package              # the installer, in target/dist
```

On Linux, install these first:

```sh
sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libasound2-dev libxkbcommon-dev libwayland-dev
```

On Windows, packaging also needs [NSIS](https://nsis.sourceforge.io/).

Some services need keys of your own, set as environment variables when building:
`LASTFM_API_KEY` and `LASTFM_SECRET` for Last.fm, `CIEL_GOOGLE_CLIENT_ID` and
`CIEL_GOOGLE_CLIENT_SECRET` for the Google Drive backup. Without them Ciel asks for the keys in
Settings.

## License

[GNU GPL version 3](LICENSE).
