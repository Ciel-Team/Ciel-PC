<div align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/diimhaze/Ciel/main/docs/assets/ciel-mark-black.svg">
    <img src="https://raw.githubusercontent.com/diimhaze/Ciel/main/docs/assets/ciel-mark-white.svg" width="144" height="144" alt="Ciel wave mark">
  </picture>

  <h1>Ciel</h1>

  <p>Ciel Desktop is a music player for Windows, macOS, and Linux, with music discovery, local playback, audio effects, and device sync.</p>

  <p>
    <a href="https://github.com/diimhaze/Ciel-PC/releases"><img src="https://img.shields.io/github/downloads/diimhaze/Ciel-PC/total?style=for-the-badge&amp;label=Downloads" alt="Desktop downloads"></a>
    <a href="https://listen.ciel.party/api/stats/live"><img src="https://listen.ciel.party/api/stats/live/badge.svg" alt="Listening now"></a>
    <a href="https://github.com/diimhaze/Ciel-PC/stargazers"><img src="https://img.shields.io/github/stars/diimhaze/Ciel-PC?style=for-the-badge&amp;label=Stars" alt="GitHub stars"></a>
  </p>

  <p>
    <a href="https://github.com/diimhaze/Ciel-PC/releases">Releases</a> ·
    <a href="https://ciel.party">Website</a> ·
    <a href="https://github.com/diimhaze/Ciel">Android and TV apps</a>
  </p>
</div>

## Explore Ciel

- 🎵 Discover music through Home, Explore, Radio, Search, and Library.
- 🎤 Follow lyrics, use karaoke features, and experiment with mixes and audio effects.
- 🎛️ Create mixes in Playlist Studio and play the Year by Year game.
- 🤖 Identify AI music by its label, name, or sound, and hide it when you prefer.
- 📥 Download music and play your own local audio files.
- 📊 Look back on your listening with Wrapped stories and shareable cards.
- 🫂 Listen together with friends using a party code.
- 📱 Pair with Ciel for Android and Android TV to control playback, move queues, and transfer files.
- 🔄 Import playlists and libraries from other music players.
- ☁️ Back up your data to a file or Google Drive.

Ciel Desktop is built with Rust. Windows 11 is the platform currently verified on a real machine; macOS and Linux builds exist but have not yet received the same hands-on testing. See [known limitations](CANT_DO.md) for details.

## Get Ciel

Download Ciel Desktop from [GitHub Releases](https://github.com/diimhaze/Ciel-PC/releases). Choose the package for your operating system and architecture. Check the release notes for platform availability and known issues.

## Build from source

You need the latest stable Rust toolchain and a C/C++ compiler suitable for your platform.

```sh
git clone https://github.com/diimhaze/Ciel-PC.git
cd Ciel-PC
cargo run -p ciel-ui
```

### Windows

- Install the Microsoft C++ Build Tools (MSVC).
- Windows 11 includes the WebView2 runtime used by the desktop UI.
- Install [NSIS](https://nsis.sourceforge.io/) to build the Windows installer.

### Linux

On Debian or Ubuntu, install the development libraries used by the desktop UI and audio backends:

```sh
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev \
  libayatana-appindicator3-dev librsvg2-dev libssl-dev libasound2-dev \
  libxkbcommon-dev libwayland-dev
```

### macOS

Install the Xcode command-line tools:

```sh
xcode-select --install
```

### Check, test, and package

Run the project's complete check:

```sh
cargo xtask check
```

Or run the individual checks:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Create distributable packages in `target/dist`:

```sh
cargo xtask package
```

On Windows, stop any running copy of Ciel before packaging because the executable may be locked. If NSIS is not installed in its usual location, set `MAKENSIS` to the path of `makensis.exe`.

## Project links

- [Ciel for Android and Android TV](https://github.com/diimhaze/Ciel) provides the mobile and TV apps.
- [Ciel Website](https://github.com/diimhaze/Ciel-Website) contains the website and its Cloudflare Worker.
- [Ciel Backend](https://github.com/diimhaze/Ciel-Backend) supports Listen Together and connected features.

## License

Ciel Desktop uses the [GNU General Public License version 3](LICENSE). Third-party libraries, models, fonts, and assets may have additional licence terms. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the notices documented in this repository.
