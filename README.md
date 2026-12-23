# Ciel Desktop

A desktop music player for Windows, macOS and Linux, written in Rust.

- Browse Home, Explore, Radio, Search and your Library.
- Listen to music with lyrics, karaoke, mixes and audio effects.
- Create mixes in Playlist Studio and play the Year by Year game.
- Find music, manage downloads and play your own local files.
- See your listening year in Wrapped stories and cards.
- Listen Together with friends using a party code.
- Pair with a phone or TV to control playback and transfer files.
- Import playlists and libraries from other music players.
- Back up your data to a file or Google Drive.

Ciel is still being developed. Windows 11 is the platform currently verified on a real machine;
the macOS and Linux builds have not yet received the same hands-on testing. See
[known limitations](CANT_DO.md) before relying on a feature or platform.

## Download

Get the build for your system from [GitHub Releases](https://github.com/diimhaze/Ciel-PC/releases).

Check the release notes for platform availability and known issues.

## Build from source

You need the latest stable Rust toolchain and a C compiler suitable for your platform.

Clone the repository and start the desktop app:

```sh
git clone https://github.com/diimhaze/Ciel-PC.git
cd Ciel-PC
cargo run -p ciel-ui
```

### Platform dependencies

**Windows**

- Install the Microsoft C++ Build Tools (MSVC).
- Windows 11 includes the WebView2 runtime used by the desktop UI.
- Install [NSIS](https://nsis.sourceforge.io/) to build the Windows installer.

**Linux**

Install the development libraries used by the desktop UI and audio backends. On Debian or Ubuntu:

```sh
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev \
  libayatana-appindicator3-dev librsvg2-dev libssl-dev libasound2-dev \
  libxkbcommon-dev libwayland-dev
```

**macOS**

Install the Xcode command-line tools:

```sh
xcode-select --install
```

### Check, test and package

Run the project's complete local check:

```sh
cargo xtask check
```

The underlying checks can also be run separately:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Create distributable packages in `target/dist`:

```sh
cargo xtask package
```

Stop any running copy of Ciel before packaging on Windows, because the operating system may
lock the executable. If NSIS is not installed in its usual location, set `MAKENSIS` to the
path of `makensis.exe`.

## Optional service credentials

Some integrations can use credentials supplied at build time:

| Environment variable | Used for |
| --- | --- |
| `LASTFM_API_KEY` | Last.fm integration |
| `LASTFM_SECRET` | Last.fm integration |
| `CIEL_GOOGLE_CLIENT_ID` | Google Drive backup |
| `CIEL_GOOGLE_CLIENT_SECRET` | Google Drive backup |

These are optional for building and running the app. When they are not supplied, Ciel can ask
for the relevant credentials in Settings. Never commit real keys, OAuth secrets, signing keys
or personal configuration files.

## Project layout

The Rust workspace is split into focused crates:

| Path | Responsibility |
| --- | --- |
| `crates/ciel-ui` | Desktop interface and application entry point |
| `crates/ciel-runtime` | Playback runtime, sessions, downloads and device coordination |
| `crates/ciel-core` | Music sources, library data, lyrics, settings and protocols |
| `crates/ciel-audio` | Audio decoding, mixing, analysis and effects |
| `crates/ciel-platform` | Operating-system integrations and device capabilities |
| `xtask` | Development checks and packaging tasks |
| `installer` | Platform installer resources |

## Project documentation

- [Known limitations](CANT_DO.md)
- [Contributing](CONTRIBUTING.md)
- [Security policy](SECURITY.md)
- [Support](SUPPORT.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)
- [Code of conduct](CODE_OF_CONDUCT.md)

## License

Ciel is licensed under the [GNU General Public License v3.0](LICENSE). Third-party components
and assets may have additional terms; see [third-party notices](THIRD_PARTY_NOTICES.md).
