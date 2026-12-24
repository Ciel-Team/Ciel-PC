//! `cargo xtask package`: puts the Windows installer, Mac disk image or Linux tarball in
//! `target/dist`, with the AutoMix and karaoke models a release includes.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};

const MODELS: [&str; 2] = [
    "crates/ciel-audio/models/beat_this_final0_q8.onnx",
    "crates/ciel-audio/models/vocals_umxhq_int8.onnx",
];

/// Licence notices that must ship with every copy of Ciel.
const NOTICES: [&str; 6] = [
    "crates/ciel-audio/models/NOTICE.txt",
    "crates/ciel-ui/assets/licenses/Jetpack_SF_Symbols.txt",
    "crates/ciel-ui/assets/licenses/SF_Symbol_Catalog.txt",
    "crates/ciel-audio/LICENSE-SIGNALSMITH",
    "crates/ciel-audio/src/automix/NOTICE.txt",
    "crates/ciel-audio/src/automix/LICENSE-AGPL",
];

pub fn package() -> Result<()> {
    super::cargo(&["build", "--release", "--locked", "-p", "ciel-ui"])?;
    let root = env::current_dir()?;
    let release = root.join("target/release");
    let dist = root.join("target/dist");
    fs::create_dir_all(&dist)?;
    let mut notices = String::new();
    for file in NOTICES {
        let text = fs::read_to_string(file).with_context(|| format!("reading {file}"))?;
        notices += &format!("---- {file}\n\n{text}\n");
    }
    // The installers take it from beside the program.
    fs::write(release.join("NOTICES.txt"), notices)?;
    // Named as the app names itself (ciel-core's updates::VERSION).
    let version = match env::var("CIEL_VERSION") {
        Ok(named) => named,
        Err(_) => {
            version(&fs::read_to_string("Cargo.toml")?).context("no version in Cargo.toml")?
        }
    };
    #[cfg(target_os = "macos")]
    super::mac::package(&release, &dist, &version)?;
    #[cfg(not(target_os = "macos"))]
    if cfg!(target_os = "linux") {
        linux(&release, &dist, &version)?;
    } else {
        ensure!(
            cfg!(windows),
            "Ciel is packaged on Windows, macOS and Linux only"
        );
        let icon = newest(&release.join("build"), "ciel-ui", "out/icon.ico")
            .context("build ciel-ui first")?;
        let done = Command::new(makensis()?)
            .current_dir(&dist)
            .arg("/NOCD")
            .arg(format!("/DVERSION={version}"))
            .arg(format!("/DAPP={}", release.display()))
            .arg(format!("/DICON={}", icon.display()))
            .arg(format!("/DLICENSE={}", root.join("LICENSE").display()))
            .arg(root.join("installer/ciel.nsi"))
            .status()?;
        ensure!(done.success(), "makensis failed");
    }
    for model in MODELS {
        let model = Path::new(model);
        fs::copy(
            model,
            dist.join(model.file_name().context("a model has a name")?),
        )?;
    }
    // Windows downloads the engine, so it goes on the release beside the models.
    if cfg!(all(windows, target_arch = "x86_64")) {
        let engine = super::engine::fetch()?;
        for file in ["onnxruntime.dll", "ENGINE_LICENSES.txt"] {
            fs::copy(engine.join(file), dist.join(file))?;
        }
    }
    println!("> target/dist holds release v{version}: the installer and what Ciel downloads");
    Ok(())
}

/// Linux's release: `Ciel-<version>-linux-<arch>.tar.gz`, a folder to unpack anywhere.
// shortcut: tarball only, never built or run on Linux. Add an AppImage once there is a
// machine to test on.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn linux(release: &Path, dist: &Path, version: &str) -> Result<()> {
    let name = format!("Ciel-{version}-linux-{}", env::consts::ARCH);
    let folder = dist.join(&name);
    let _ = fs::remove_dir_all(&folder);
    // The `resources` folder is how Ciel knows it is installed (identity.rs).
    fs::create_dir_all(folder.join("resources"))?;
    for (from, to) in [
        (release.join("ciel"), "ciel"),
        (
            "crates/ciel-ui/assets/brand/snow-original.png".into(),
            "resources/app.ciel.haze.png",
        ),
        (
            "installer/app.ciel.haze.desktop".into(),
            "app.ciel.haze.desktop",
        ),
        ("LICENSE".into(), "LICENSE"),
        (release.join("NOTICES.txt"), "NOTICES.txt"),
    ] {
        fs::copy(&from, folder.join(to)).with_context(|| format!("copying {}", from.display()))?;
    }
    let done = Command::new("tar")
        .current_dir(dist)
        .args(["-czf", &format!("{name}.tar.gz"), &name])
        .status()?;
    ensure!(done.success(), "tar failed");
    fs::remove_dir_all(&folder)?;
    Ok(())
}

/// The workspace's version: the first `version = "..."` line.
fn version(manifest: &str) -> Option<String> {
    manifest.lines().find_map(|line| {
        let rest = line
            .trim()
            .strip_prefix("version")?
            .trim_start()
            .strip_prefix('=')?;
        Some(rest.trim().trim_matches('"').to_owned())
    })
}

/// The newest `<folder>/<prefix>*/<file>` or `<folder>/<prefix>/*/<file>`: Cargo keeps
/// one per build of ciel-ui, in either layout depending on its version.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn newest(folder: &Path, prefix: &str, file: &str) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .flat_map(|entry| {
            let inner = fs::read_dir(entry.path()).into_iter().flatten().flatten();
            let inner: Vec<PathBuf> = inner.map(|entry| entry.path().join(file)).collect();
            [entry.path().join(file)].into_iter().chain(inner)
        })
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .max()
        .map(|(_, path)| path)
}

/// The Mac app's Info.plist. Finding phones needs local network permission for
/// `_ciel._tcp`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn mac_info(version: &str) -> String {
    let pairs = [
        ("CFBundleName", "Ciel"),
        ("CFBundleDisplayName", "Ciel"),
        ("CFBundleIdentifier", ciel_core::identity::APP_ID),
        ("CFBundleExecutable", "ciel"),
        ("CFBundleIconFile", "ciel"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", env!("CIEL_VERSION_CODE")),
        ("LSMinimumSystemVersion", "11.0"),
        ("LSApplicationCategoryType", "public.app-category.music"),
        (
            "NSLocalNetworkUsageDescription",
            "Ciel finds your phone on this network to play there and share addons.",
        ),
    ];
    let pairs: String = pairs
        .iter()
        .map(|(key, value)| format!("\t<key>{key}</key>\n\t<string>{value}</string>\n"))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n{pairs}\t<key>NSHighResolutionCapable</key>\n\t<true/>\n\t<key>NSBonjourServices</key>\n\t<array>\n\t\t<string>_ciel._tcp</string>\n\t</array>\n</dict>\n</plist>\n"
    )
}

/// A Mac icon file containing one 1024 px PNG (`ic10`); macOS scales it down.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn icns(png: &[u8]) -> Vec<u8> {
    let entry = 8 + png.len() as u32;
    let mut icns = b"icns".to_vec();
    icns.extend((8 + entry).to_be_bytes());
    icns.extend(b"ic10");
    icns.extend(entry.to_be_bytes());
    icns.extend(png);
    icns
}

/// `MAKENSIS`, else the NSIS electron-builder keeps in its cache.
#[cfg_attr(not(windows), allow(dead_code))]
fn makensis() -> Result<PathBuf> {
    if let Some(path) = env::var_os("MAKENSIS") {
        return Ok(path.into());
    }
    // Where NSIS installs itself, as on GitHub's Windows runners.
    let usual = env::var_os("ProgramFiles(x86)")
        .map(|folder| PathBuf::from(folder).join("NSIS/makensis.exe"));
    if let Some(path) = usual.filter(|path| path.is_file()) {
        return Ok(path);
    }
    let cache = PathBuf::from(env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is unset")?)
        .join("electron-builder/Cache/nsis-3.0.4.1");
    fs::read_dir(&cache)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("Bin/makensis.exe"))
        .find(|path| path.is_file())
        .context("no makensis: install NSIS, or set MAKENSIS")
}

#[test]
fn the_mac_app_says_what_it_is() {
    let info = mac_info("3.1.0");
    assert!(info.contains("<key>CFBundleExecutable</key>\n\t<string>ciel</string>"));
    assert!(info.contains("<string>3.1.0</string>") && info.contains("_ciel._tcp"));
    let build = format!(
        "<key>CFBundleVersion</key>\n\t<string>{}</string>",
        env!("CIEL_VERSION_CODE")
    );
    assert!(info.contains(&build));
    let icon = icns(b"\x89PNG");
    assert_eq!(icon.len(), 20);
    assert_eq!(&icon[4..8], &20u32.to_be_bytes());
    assert_eq!(&icon[8..12], b"ic10");
}

#[test]
fn the_version_is_the_first_one() {
    let manifest = "[workspace.package]\nedition = \"2024\"\nversion = \"3.0.0-beta.1\"\n";
    assert_eq!(version(manifest).as_deref(), Some("3.0.0-beta.1"));
}
