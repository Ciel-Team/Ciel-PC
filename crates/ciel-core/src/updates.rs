//! Software updates, as the phone (AppUpdateChecker) and Ciel Desktop (`updates.ts`,
//! `updateRelease.ts`) do them: the latest release of Ciel's public repository is read,
//! and when it is newer, this computer's installer is downloaded, checked against the
//! size and SHA-256 GitHub published for it, and kept for the app to run.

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

/// The Rust app's own repository: its installers and AI models are published here.
pub const REPOSITORY: &str = "diimhaze/Ciel-PC";
pub const RELEASES_PAGE: &str = "https://github.com/diimhaze/Ciel-PC/releases/latest";
/// Ciel Desktop 2.x's: its installers take back the place this one took over, so going
/// back to 2.x needs no uninstall.
pub const ELECTRON_REPOSITORY: &str = "diimhaze/Ciel-Desktop";
const PATIENCE: Duration = Duration::from_secs(15);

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

fn parts(version: &str) -> (Vec<u64>, bool) {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let (base, pre) = version
        .split_once('-')
        .map_or((version, false), |(base, _)| (base, true));
    (
        base.split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect(),
        pre,
    )
}

/// Numbers dot by dot, so 1.10 outranks 1.9 and 1.11 equals 1.11.0; as on the phone, a
/// `-beta` counts as older than the release with the same numbers.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let ((l, l_pre), (c, c_pre)) = (parts(latest), parts(current));
    for i in 0..l.len().max(c.len()) {
        let (a, b) = (
            l.get(i).copied().unwrap_or(0),
            c.get(i).copied().unwrap_or(0),
        );
        if a != b {
            return a > b;
        }
    }
    c_pre && !l_pre
}

/// The endings of the installers this computer takes, best first: an ARM computer takes an
/// ARM build, then the x64 one. A Mac takes the disk image, as 2.x's releases have it too.
/// shortcut: Linux takes none, so it is sent to the release page; give it its own when it ships.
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
    Some(Update {
        version: version.to_owned(),
        notes: notes.map(str::to_owned),
        asset,
    })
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

/// Asks GitHub for the latest release.
pub fn check(current: &str) -> Result<Option<Update>> {
    let Some(release) = ask_github(&format!("{REPOSITORY}/releases/latest"))? else {
        return Ok(None);
    };
    Ok(read_release(&release, current, THIS_COMPUTER))
}

/// Every version with an installer for this computer other than current, newest first:
/// this app's, then 2.x's. Installing an older one goes back to it, settings and all.
pub fn versions(current: &str) -> Result<Vec<Update>> {
    let mut all = Vec::new();
    for repository in [REPOSITORY, ELECTRON_REPOSITORY] {
        if let Some(releases) = ask_github(&format!("{repository}/releases?per_page=30"))? {
            all.extend(read_versions(&releases, current, THIS_COMPUTER));
        }
    }
    Ok(all)
}

pub fn read_versions(releases: &Value, current: &str, ends: &[&str]) -> Vec<Update> {
    let releases = releases.as_array().map(Vec::as_slice).unwrap_or_default();
    // Any full release counts, older or newer, so long as it has an installer.
    let usable = releases
        .iter()
        .filter_map(|release| read_release(release, "0", ends));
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
mod tests {
    use serde_json::json;

    use super::*;

    const WINDOWS: &[&str] = &["-win-x64.exe"];
    const MAC: &[&str] = &["-mac-arm64.dmg", "-mac-x64.dmg"];

    #[test]
    fn versions_compare_by_number_and_a_beta_comes_first() {
        assert!(is_newer("1.10", "1.9"));
        assert!(!is_newer("1.11", "1.11.0"));
        assert!(is_newer("3.0.0", "3.0.0-dev"));
        assert!(!is_newer("3.0.0-beta", "3.0.0"));
        assert!(!is_newer("2.0.5", "3.0.0-dev"));
    }

    #[test]
    #[ignore = "asks GitHub"]
    fn ciel_desktop_2_can_be_gone_back_to() {
        let found = versions("3.0.0").unwrap();
        println!("{:?}", found.iter().map(|u| &u.version).collect::<Vec<_>>());
        let two = found
            .iter()
            .find(|u| u.version == "2.0.5")
            .expect("2.0.5 is listed");
        assert!(two.asset.as_ref().unwrap().name.ends_with("-win-x64.exe"));
    }

    #[test]
    fn older_versions_with_an_installer_can_be_gone_back_to() {
        let digest = format!("sha256:{}", "b".repeat(64));
        let release = |tag: &str, file: &str| json!({ "tag_name": tag, "assets": [{ "name": file, "browser_download_url": "https://x", "digest": digest }] });
        let releases = json!([
            release("v3.0.0", "Ciel-3.0.0-win-x64.exe"),
            release("v2.0.5", "Ciel-2.0.5-win-x64.exe"),
            release("v2.0.4", "Ciel-2.0.4-mac-x64.dmg"),
        ]);
        let found = read_versions(&releases, "3.0.0", WINDOWS);
        let versions: Vec<&str> = found.iter().map(|u| u.version.as_str()).collect();
        // Not the one running, and not one without a Windows installer.
        assert_eq!(versions, ["2.0.5"]);
    }

    #[test]
    fn a_release_offers_this_computers_checked_installer() {
        let digest = "a".repeat(64);
        let release = json!({
            "tag_name": "v3.1.0", "body": "Better things.",
            "assets": [
                { "name": "Ciel-3.1.0-mac-x64.dmg", "browser_download_url": "https://x/mac", "digest": format!("sha256:{digest}") },
                { "name": "Ciel-3.1.0-win-x64.exe", "browser_download_url": "https://x/win", "size": 5, "digest": format!("sha256:{digest}"), "state": "uploaded" },
            ],
        });
        let update = read_release(&release, "3.0.0", WINDOWS).unwrap();
        assert_eq!(
            (update.version.as_str(), update.notes.as_deref()),
            ("3.1.0", Some("Better things."))
        );
        assert_eq!(update.asset.unwrap().url, "https://x/win");
        // An Apple-chip Mac takes the Intel disk image when there is no other.
        let mac = read_release(&release, "3.0.0", MAC).unwrap();
        assert_eq!(mac.asset.unwrap().url, "https://x/mac");
        assert_eq!(read_release(&release, "3.1.0", WINDOWS), None);
        let mut pre = release.clone();
        pre["prerelease"] = json!(true);
        assert_eq!(read_release(&pre, "3.0.0", WINDOWS), None);
        let mut unchecked = release;
        unchecked["assets"][1]["digest"] = json!(null);
        assert_eq!(
            read_release(&unchecked, "3.0.0", WINDOWS).unwrap().asset,
            None
        );
    }

    #[test]
    #[ignore = "asks GitHub; needs a public release on Ciel-PC"]
    fn the_latest_release_is_offered_to_an_older_copy() {
        let update = check("2.0.0").unwrap().expect("a release newer than 2.0.0");
        let asset = update.asset.expect("a checked Windows installer");
        assert!(asset.name.ends_with("-win-x64.exe"), "{}", asset.name);
        assert!(check("99.0").unwrap().is_none());
    }

    #[test]
    #[ignore = "downloads from GitHub"]
    fn a_download_is_kept_only_when_its_size_and_sum_match() {
        let url = "https://github.com/diimhaze/Ciel-Desktop/releases/download/v2.0.5/SHA256SUMS";
        let sha256 = "ec78a8c20a8eca2314fa6198516874f393960deecc6fe5466dc7189ca8448583".to_owned();
        let asset = Asset {
            name: "SHA256SUMS".into(),
            url: url.into(),
            size: Some(745),
            sha256,
        };
        let folder = std::env::temp_dir().join("ciel-update-test");
        let (never, mut seen) = (AtomicBool::new(false), 0.0);
        let file = download(&asset, &folder, &never, |fraction| seen = fraction).unwrap();
        assert_eq!((fs::metadata(&file).unwrap().len(), seen), (745, 1.0));
        let wrong = Asset {
            sha256: "0".repeat(64),
            ..asset
        };
        assert!(download(&wrong, &folder, &never, |_| {}).is_err());
        assert!(!folder.join("SHA256SUMS.part").exists());
        let _ = fs::remove_dir_all(folder);
    }
}
