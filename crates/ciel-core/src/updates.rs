//! Software updates, the same way the phone and web desktop apps do them: read the latest
//! release on GitHub; if it is newer, download this computer's installer, check its size
//! and SHA-256 against what GitHub published, and keep it to run.

use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

use anyhow::{Result, bail};

mod install;
pub use install::install;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ureq::Agent;

/// This app's repository: its installers and AI models are published there.
pub const REPOSITORY: &str = "diimhaze/Ciel-PC";
pub const RELEASES_PAGE: &str = "https://github.com/diimhaze/Ciel-PC/releases/latest";
/// Version 2's repository: its installers replace this app, so you can go back without
/// uninstalling.
pub const ELECTRON_REPOSITORY: &str = "diimhaze/Ciel-Desktop";
const PATIENCE: Duration = Duration::from_secs(15);
/// The version of this copy. The release workflows name it (a nightly is
/// "3.0.1-nightly.2"); a build by hand takes Cargo.toml's.
pub const VERSION: &str = match option_env!("CIEL_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// The installer this computer takes from a release.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: Option<u64>,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    /// The release's tag without its `v`.
    pub version: String,
    /// "What's new", as the release's Markdown.
    pub notes: Option<String>,
    /// None when the release has no installer for this computer: the release page then.
    pub asset: Option<Asset>,
}

/// The numbers, then the place among versions with the same numbers: a beta first, then
/// each nightly by its own number, then the release.
fn parts(version: &str) -> (Vec<u64>, u64) {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let (base, place) = match version.split_once('-') {
        None => (version, u64::MAX),
        Some((base, pre)) => {
            let nightly = pre.strip_prefix("nightly.");
            (base, nightly.and_then(|n| n.parse().ok()).unwrap_or(0))
        }
    };
    (
        base.split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect(),
        place,
    )
}

/// Numbers dot by dot, so 1.10 outranks 1.9 and 1.11 equals 1.11.0; as on the phone, a
/// `-beta` counts as older than the release with the same numbers.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let ((l, l_place), (c, c_place)) = (parts(latest), parts(current));
    for i in 0..l.len().max(c.len()) {
        let (a, b) = (
            l.get(i).copied().unwrap_or(0),
            c.get(i).copied().unwrap_or(0),
        );
        if a != b {
            return a > b;
        }
    }
    l_place > c_place
}

/// The installer file types this computer accepts, best first. An ARM computer prefers an
/// ARM build, then x64. A Mac takes the disk image.
///
/// shortcut: Linux has none yet, so it is sent to the release page.
pub const THIS_COMPUTER: &[&str] = if cfg!(target_os = "macos") {
    if cfg!(target_arch = "aarch64") {
        &["-mac-arm64.dmg", "-mac-x64.dmg"]
    } else {
        &["-mac-x64.dmg"]
    }
} else if !cfg!(windows) {
    &[]
} else if cfg!(target_arch = "aarch64") {
    &["-win-arm64.exe", "-win-x64.exe"]
} else {
    &["-win-x64.exe"]
};

/// What GitHub's `releases/latest` answer offers a copy at `current`, or None when it
/// isn't newer or isn't a full release. Only an installer GitHub published a SHA-256 for,
/// with one of the endings `ends`, is offered.
pub fn read_release(release: &Value, current: &str, ends: &[&str]) -> Option<Update> {
    if release["draft"] == true || release["prerelease"] == true {
        return None;
    }
    let version = release["tag_name"]
        .as_str()?
        .trim()
        .trim_start_matches(['v', 'V']);
    if !version.starts_with(|c: char| c.is_ascii_digit()) || !is_newer(version, current) {
        return None;
    }
    Some(offered(release, version.to_owned(), ends))
}

/// A release as an update, with this computer's installer if it has one.
fn offered(release: &Value, version: String, ends: &[&str]) -> Update {
    let assets = release["assets"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let asset = ends.iter().find_map(|end| {
        assets.iter().find_map(|asset| {
            let name = asset["name"].as_str()?;
            let uploaded = asset.get("state").is_none_or(|state| state == "uploaded");
            let sha256 = asset["digest"]
                .as_str()?
                .trim_start_matches("sha256:")
                .to_lowercase();
            let sane = sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit());
            let url = asset["browser_download_url"].as_str()?.to_owned();
            let size = asset["size"].as_u64();
            let wanted = uploaded && sane && name.to_lowercase().ends_with(end);
            wanted.then(|| Asset {
                name: name.to_owned(),
                url,
                size,
                sha256,
            })
        })
    });
    let notes = release["body"]
        .as_str()
        .filter(|body| !body.trim().is_empty());
    Update {
        version,
        notes: notes.map(str::to_owned),
        asset,
    }
}

/// A nightly release's version from its tag: `nightly-3.0.1-2` is "3.0.1-nightly.2".
fn nightly_version(release: &Value) -> Option<String> {
    let tag = release["tag_name"].as_str()?.strip_prefix("nightly-")?;
    let (version, number) = tag.rsplit_once('-')?;
    let number: u64 = number.parse().ok()?;
    Some(format!("{version}-nightly.{number}"))
}

/// The tag of the release that a build at `version` came out in.
pub fn release_tag(version: &str) -> String {
    match version.split_once("-nightly.") {
        Some((base, number)) => format!("nightly-{base}-{number}"),
        None => format!("v{version}"),
    }
}

/// The version of a published test build, or None for any other release.
fn test_build(release: &Value) -> Option<String> {
    let published = release["draft"] != true && release["prerelease"] == true;
    published.then(|| nightly_version(release)).flatten()
}

/// The newest test build, if it is newer than a copy at `current`.
pub fn read_nightly(releases: &Value, current: &str, ends: &[&str]) -> Option<Update> {
    let releases = releases.as_array()?.iter();
    let nightlies = releases.filter_map(|release| Some((test_build(release)?, release)));
    let (version, newest) = nightlies.max_by_key(|(version, _)| parts(version))?;
    if !is_newer(&version, current) {
        return None;
    }
    let update = offered(newest, version, ends);
    update.asset.is_some().then_some(update)
}

/// The version the next nightly is built as, from GitHub's list of releases. It carries
/// the number of the stable it leads to (`source` once that is ahead of the last one,
/// else the next patch), and counts from 1.
pub fn next_nightly(releases: &str, source: &str) -> Result<String> {
    let releases: Value = serde_json::from_str(releases)?;
    let releases = releases.as_array().map(Vec::as_slice).unwrap_or_default();
    let published = releases.iter().filter(|release| release["draft"] != true);
    let stable = published
        .clone()
        .filter(|release| release["prerelease"] != true)
        .filter_map(|release| release["tag_name"].as_str())
        .map(|tag| tag.trim_start_matches(['v', 'V']))
        .filter(|tag| tag.starts_with(|c: char| c.is_ascii_digit()))
        .reduce(|a, b| if is_newer(b, a) { b } else { a });
    let target = match stable {
        Some(stable) if !is_newer(source, stable) => {
            let mut numbers = parts(stable).0;
            numbers.resize(3, 0);
            format!("{}.{}.{}", numbers[0], numbers[1], numbers[2] + 1)
        }
        _ => source.to_owned(),
    };
    let last = published
        .filter_map(nightly_version)
        .filter_map(|version| {
            let (base, number) = version.split_once("-nightly.")?;
            (base == target).then(|| number.parse::<u64>().ok())?
        })
        .max();
    Ok(format!("{target}-nightly.{}", last.unwrap_or(0) + 1))
}

/// GitHub's answer at path, or None when there is nothing there (no release yet).
fn ask_github(path: &str) -> Result<Option<Value>> {
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(PATIENCE))
        .build()
        .into();
    let answer = agent
        .get(format!("https://api.github.com/repos/{path}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call();
    match answer {
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        answer => Ok(Some(answer?.body_mut().read_json()?)),
    }
}

/// Asks GitHub for a newer release and, with `nightly`, for a newer test build when there
/// is none.
pub fn check(current: &str, nightly: bool) -> Result<Option<Update>> {
    let release = ask_github(&format!("{REPOSITORY}/releases/latest"))?;
    let update = release.and_then(|release| read_release(&release, current, THIS_COMPUTER));
    if update.is_some() || !nightly {
        return Ok(update);
    }
    let releases = ask_github(&format!("{REPOSITORY}/releases?per_page=30"))?;
    Ok(releases.and_then(|releases| read_nightly(&releases, current, THIS_COMPUTER)))
}

/// Every version with an installer for this computer other than current, newest first:
/// this app's, then version 2's. Installing an older one goes back to it, settings and all.
/// With `nightly`, test builds are listed too.
pub fn versions(current: &str, nightly: bool) -> Result<Vec<Update>> {
    let mut all = Vec::new();
    for repository in [REPOSITORY, ELECTRON_REPOSITORY] {
        if let Some(releases) = ask_github(&format!("{repository}/releases?per_page=30"))? {
            all.extend(read_versions(&releases, current, THIS_COMPUTER, nightly));
        }
    }
    Ok(all)
}

pub fn read_versions(releases: &Value, current: &str, ends: &[&str], nightly: bool) -> Vec<Update> {
    let releases = releases.as_array().map(Vec::as_slice).unwrap_or_default();
    // Any full release counts, older or newer, so long as it has an installer.
    let usable = releases.iter().filter_map(|release| {
        let test = || test_build(release).filter(|_| nightly);
        read_release(release, "0", ends).or_else(|| Some(offered(release, test()?, ends)))
    });
    let usable = usable.filter(|update| update.asset.is_some());
    usable
        .filter(|update| parts(&update.version) != parts(current))
        .collect()
}

/// A file's SHA-256, as lowercase hex.
pub fn file_sum(path: &Path) -> Result<String> {
    Ok(Sha256::digest(fs::read(path)?)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Downloads the installer into `folder`, telling `progress` how far it got, and gives
/// its place once the size and SHA-256 match. `cancel` stops it, leaving nothing behind.
pub fn download(
    asset: &Asset,
    folder: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f64),
) -> Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let target = folder.join(&asset.name);
    let partial = target.with_extension("part");
    let written = (|| -> Result<()> {
        let agent: Agent = Agent::config_builder()
            .timeout_connect(Some(PATIENCE))
            .build()
            .into();
        let mut response = agent.get(&asset.url).call()?;
        let total = asset.size.or_else(|| response.body().content_length());
        let mut body = response.body_mut().with_config().limit(u64::MAX).reader();
        let (mut file, mut hash, mut done) = (File::create(&partial)?, Sha256::new(), 0u64);
        let mut buffer = vec![0; 1 << 16];
        loop {
            if cancel.load(Relaxed) {
                bail!("cancelled");
            }
            let read = body.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])?;
            hash.update(&buffer[..read]);
            done += read as u64;
            if let Some(total) = total {
                progress((done as f64 / total as f64).min(1.0));
            }
        }
        if asset.size.is_some_and(|size| size != done) {
            bail!("The download is incomplete. Try again.");
        }
        let sum: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if sum != asset.sha256 {
            bail!("The download failed its SHA-256 check.");
        }
        Ok(())
    })();
    if let Err(problem) = written {
        let _ = fs::remove_file(&partial);
        return Err(problem);
    }
    fs::rename(&partial, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests;
