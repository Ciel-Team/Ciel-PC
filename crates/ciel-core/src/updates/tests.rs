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
fn the_newest_nightly_is_offered_to_a_copy_behind_it() {
    let digest = format!("sha256:{}", "c".repeat(64));
    let release = |tag: &str, pre: bool| json!({ "tag_name": tag, "prerelease": pre, "assets": [{ "name": "Ciel-3.0.0-win-x64.exe", "browser_download_url": "https://x", "digest": digest }] });
    let releases = json!([
        release("nightly-41", true),
        release("nightly-43", true),
        release("v9.0.0", false),
        release("aimodels", true),
    ]);
    let found = |running| read_nightly(&releases, running, WINDOWS).map(|u| u.version);
    // A nightly behind it, and a release that was never a nightly, are both offered it.
    assert_eq!(found(Some(42)).as_deref(), Some("nightly 43"));
    assert_eq!(found(None).as_deref(), Some("nightly 43"));
    assert_eq!(found(Some(43)), None);
    assert_eq!(read_nightly(&releases, None, MAC), None);
}

#[test]
#[ignore = "asks GitHub; needs a public release on Ciel-PC"]
fn the_latest_release_is_offered_to_an_older_copy() {
    let update = check("2.0.0", false)
        .unwrap()
        .expect("a release newer than 2.0.0");
    let asset = update.asset.expect("a checked Windows installer");
    assert!(asset.name.ends_with("-win-x64.exe"), "{}", asset.name);
    assert!(check("99.0", false).unwrap().is_none());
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
