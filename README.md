<!--
  Ciel Desktop — project README
  Keep badges and links pointed at this repository.
-->

<div align="center">
  <img src="https://raw.githubusercontent.com/diimhaze/Ciel-PC/main/crates/ciel-ui/assets/brand/ciel.png" alt="Ciel logo" width="132" />

  <h1>Ciel Desktop</h1>

  <p><strong>Your music, your way.</strong></p>

  <p>
    A music player for Windows, macOS and Linux, built with Rust.
    Discover music, shape your sound, manage your library and listen together.
  </p>

  <p>
    <a href="https://github.com/diimhaze/Ciel-PC/releases">
      <img alt="Releases" src="https://img.shields.io/badge/Download-GitHub%20Releases-5865F2?style=for-the-badge&logo=github&logoColor=white" />
    </a>
    <a href="https://github.com/diimhaze/Ciel-PC/actions/workflows/check.yml">
      <img alt="CI" src="https://img.shields.io/github/actions/workflow/status/diimhaze/Ciel-PC/check.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=checks" />
    </a>
    <a href="https://github.com/diimhaze/Ciel-PC/blob/main/LICENSE">
      <img alt="License: GPL-3.0" src="https://img.shields.io/github/license/diimhaze/Ciel-PC?style=for-the-badge&label=license" />
    </a>
  </p>

  <p>
    <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square&logo=rust&logoColor=white" />
    <img alt="Windows 11 verified" src="https://img.shields.io/badge/Windows%2011-verified-success?style=flat-square&logo=windows&logoColor=white" />
    <img alt="macOS and Linux experimental" src="https://img.shields.io/badge/macOS%20%2F%20Linux-not%20verified-orange?style=flat-square" />
    <a href="https://github.com/diimhaze/Ciel-PC/stargazers">
      <img alt="GitHub stars" src="https://img.shields.io/github/stars/diimhaze/Ciel-PC?style=flat-square&logo=github" />
    </a>
    <a href="https://github.com/diimhaze/Ciel-PC/issues">
      <img alt="GitHub issues" src="https://img.shields.io/github/issues/diimhaze/Ciel-PC?style=flat-square&logo=github" />
    </a>
    <a href="https://github.com/diimhaze/Ciel-PC/pulls">
      <img alt="Pull requests" src="https://img.shields.io/github/issues-pr/diimhaze/Ciel-PC?style=flat-square&logo=github" />
    </a>
  </p>

  <p>
    <a href="https://github.com/diimhaze/Ciel-PC/releases">Downloads</a>
    ·
    <a href="https://github.com/diimhaze/Ciel-PC/issues">Issues</a>
    ·
    <a href="https://github.com/diimhaze/Ciel-PC/blob/main/CONTRIBUTING.md">Contributing</a>
    ·
    <a href="https://github.com/diimhaze/Ciel-PC/blob/main/SECURITY.md">Security</a>
  </p>
</div>

---

## ✨ Features

- 🎧 **Music discovery** — Browse Home, Explore, Radio, Search and your Library, with or without a YouTube Music sign-in.
- 🎤 **Lyrics and karaoke** — Follow lyrics, separate vocals and make music your own.
- 🎚️ **Audio tools** — Shape playback with effects, mixing and audio controls.
- 🎛️ **Playlist Studio** — Create and experiment with mixes, and play the Year by Year game.
- 🤖 **AI music labels** — Identify AI music through its label, name or sound, and hide it when you prefer.
- 📥 **Your music** — Download tracks and play your own local audio files.
- 📊 **Wrapped** — Look back on your listening with stories and cards you can share as an image or GIF.
- 🫂 **Listen Together** — Listen with friends using a party code.
- 📱 **Phone and TV pairing** — Connect with Ciel on Android to control playback, move queues and transfer files.
- 🔄 **Library imports** — Bring in playlists and libraries from other music players.
- ☁️ **Backups** — Back up your data to a file or Google Drive.

Ciel Desktop is the desktop companion to [Ciel for Android and Android TV](https://github.com/diimhaze/Ciel).

## 🖥️ Platforms

| Platform | Status |
| --- | --- |
| Windows 11 | Built and tested on a real machine |
| macOS (Apple silicon and Intel) | Build targets exist; not yet verified on real Macs |
| Linux | Build target exists; not yet verified on a real Linux machine |

The macOS and Linux versions use the same codebase, but platform support should be considered
experimental until builds and app behaviour are tested on those systems. See
[known limitations](CANT_DO.md) for details.

## 📦 Download

Get Ciel Desktop from **[GitHub Releases](https://github.com/diimhaze/Ciel-PC/releases)**.

Choose the package for your operating system and architecture. Read the release notes for
platform availability and known issues.

## 🛠️ Build from source

### Requirements

- Latest stable Rust toolchain.
- A native C/C++ compiler suitable for your operating system.
- Platform-specific development libraries listed below.

Clone the repository:

```sh
git clone https://github.com/diimhaze/Ciel-PC.git
cd Ciel-PC
```

Run the desktop app:

```sh
cargo run -p ciel-ui
```

### 🪟 Windows

- Install the Microsoft C++ Build Tools (MSVC).
- Windows 11 includes the WebView2 runtime used by the desktop UI.
- Install [NSIS](https://nsis.sourceforge.io/) to build the Windows installer.

### 🐧 Linux

On Debian or Ubuntu, install the desktop and audio development libraries:

```sh
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev \
  libayatana-appindicator3-dev librsvg2-dev libssl-dev libasound2-dev \
  libxkbcommon-dev libwayland-dev
```

Other distributions may use different package names.

### 🍎 macOS

Install the Xcode command-line tools:

```sh
xcode-select --install
```

### ✅ Check, test and package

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

On Windows, stop any running copy of Ciel before packaging because the executable may be locked.
If NSIS is not installed in its usual location, set `MAKENSIS` to the path of `makensis.exe`.

## 🔑 Optional service credentials

Some integrations can use credentials supplied at build time:

| Environment variable | Used for |
| --- | --- |
| `LASTFM_API_KEY` | Last.fm integration |
| `LASTFM_SECRET` | Last.fm integration |
| `CIEL_GOOGLE_CLIENT_ID` | Google Drive backup |
| `CIEL_GOOGLE_CLIENT_SECRET` | Google Drive backup |

These values are optional for building and running the app. When they are not supplied, Ciel can
ask for the relevant credentials in Settings.

**Never commit real API keys, OAuth secrets, signing keys or personal configuration files.**

## 🧱 Project structure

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

## 📚 Documentation

- 📋 [Known limitations](CANT_DO.md)
- 🤝 [Contributing](CONTRIBUTING.md)
- 🛡️ [Security policy](SECURITY.md)
- 💬 [Support](SUPPORT.md)
- 👥 [Contributors](CONTRIBUTORS.md)
- ❤️ [Code of Conduct](CODE_OF_CONDUCT.md)
- 📄 [Third-party notices](THIRD_PARTY_NOTICES.md)

## 🧩 Related projects

- [Ciel for Android and Android TV](https://github.com/diimhaze/Ciel)

## 📜 License

Ciel Desktop is licensed under the **[GNU General Public License v3.0](LICENSE)**.

Third-party libraries, models, fonts and assets may have additional licence terms. See
[third-party notices](THIRD_PARTY_NOTICES.md) for the notices currently documented in this
repository.
