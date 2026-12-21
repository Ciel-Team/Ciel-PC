<div align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/ciel-mark-black.svg">
    <img src="docs/assets/ciel-mark-white.svg" width="144" height="144" alt="Ciel wave mark">
  </picture>

  <h1>Ciel for Desktop</h1>

  <p>A native music player for Windows with music discovery, radio, synced lyrics, and shared listening, written in Rust and Slint.</p>

  <p>
    <a href="https://github.com/diimhaze/Ciel-PC/releases"><img src="https://img.shields.io/github/downloads/diimhaze/Ciel-PC/total?style=for-the-badge&amp;label=Downloads" alt="Total downloads"></a>
    <a href="https://listen.ciel.party/api/stats/live"><img src="https://listen.ciel.party/api/stats/live/badge.svg" alt="Listening now"></a>
    <a href="https://github.com/diimhaze/Ciel-PC/stargazers"><img src="https://img.shields.io/github/stars/diimhaze/Ciel-PC?style=for-the-badge&amp;label=Stars" alt="GitHub stars"></a>
  </p>

  <p>
    <a href="https://github.com/diimhaze/Ciel-PC/releases">Releases</a> ·
    <a href="https://ciel.party">Website</a> ·
    <a href="https://github.com/diimhaze/ciel-addon">Ciel addons</a> ·
    <a href="https://github.com/diimhaze/Ciel">Ciel for Android</a> ·
    <a href="#build-from-source">Build from source</a>
  </p>
</div>


## Explore Ciel

- Browse Home, Explore, Moods, Radio, Library, and Search across your enabled music sources.
- Choose one or more countries for regional music recommendations.
- Sing along with synced lyrics from many providers, word by word, with karaoke that takes the vocals out.
- Let Automix blend one song into the next, or crossfade between them.
- Describe a mix in your own words and let Studio build it, with models that run on your computer.
- Listen together with friends using shared party codes.
- Pair your phone with Ciel Connect to control playback, hand music over, and share lyrics and addons.
- Shape playback with the equalizer, spatial sound, reverb, exclusive output, and the Audio Pipeline view.
- Look back on your listening with Replay and its cards.
- Personalize the interface with themes, accents, animated artwork, and a glassy full-screen player.

## Get Ciel

Visit [GitHub Releases](https://github.com/diimhaze/Ciel-PC/releases) for the Windows installer. The AI models download on demand from the same release, so the installer stays small.

Coming from Ciel Desktop 2.x? Ciel picks up your settings, library, Replay, Local Music, and paired phones.

## Build from source

Install the latest stable [Rust](https://rustup.rs) toolchain (edition 2024), then clone the repository and run the app from its root.

```sh
git clone https://github.com/diimhaze/Ciel-PC.git
cd Ciel-PC
cargo run -p ciel-app
```

A development build keeps its own data, apart from an installed Ciel.

Run every check (formatting, lints, the style rules, and the tests) with

```sh
cargo xtask check
```

To build the Windows installer and the AI models a release carries into `target/dist`, install [NSIS](https://nsis.sourceforge.io) and run `cargo xtask package`. On a Mac the same command builds `Ciel.app` into `Ciel-<version>-mac-arm64.dmg`; the **Mac release** workflow does it on GitHub and puts the disk image on the release, where a Mac's Ciel finds its updates. Away from Windows there is no tray, taskbar player, mini player or exclusive output; a Mac decodes music videos and moving artwork with AVFoundation.

## Project layout

| Folder | What it holds |
| --- | --- |
| `crates/ciel-app` | The window, its screens in Slint, and the player |
| `crates/ciel-audio` | Decoding, resampling, effects, Automix, and the audio models |
| `crates/ciel-core` | Music sources, lyrics, Listen Together, Ciel Connect, Studio, and the stored data |
| `crates/ciel-platform` | What Ciel asks of Windows: the taskbar, tray, media keys, Discord, and sealed secrets |
| `xtask` | `cargo xtask check` and `cargo xtask package` |
| `docs` | The plan, phase by phase, and what each trial proved |

## Project links

- [Ciel](https://github.com/diimhaze/Ciel) is Ciel for Android and Android TV.
- [Ciel Desktop](https://github.com/diimhaze/Ciel-Desktop) is the 2.x desktop app this one replaces.
- [Ciel Website](https://github.com/diimhaze/Ciel-Website) hosts the website and its Cloudflare Worker.
- [Ciel Backend](https://github.com/diimhaze/Ciel-Backend) provides Listen Together, accounts, and device codes.

## License

Ciel is distributed under the [GNU GPL version 3](LICENSE).
