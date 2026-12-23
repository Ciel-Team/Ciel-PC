//! Two profiles on this computer pair and use each other over the loopback address.

use std::path::{Path, PathBuf};

use ciel_core::{
    link::{hex, random},
    model::Track,
    store::{Library, Store},
};

use crate::{Runtime, online::Online, own_library};

pub(super) fn open(folder: &Path) -> Runtime {
    let library = Library::open(folder, Some(folder.join("Music"))).unwrap();
    let store = Store::open(folder, &library).unwrap();
    let runtime = Runtime::start(Online::new(folder, store)).unwrap();
    runtime.link().keep_music_in(folder.join("Music"));
    runtime
}

fn liked(id: &str) -> Track {
    Track {
        video_id: id.into(),
        title: "Song".into(),
        ..Track::default()
    }
}

pub(super) fn scratch() -> PathBuf {
    std::env::temp_dir().join(format!("ciel-link-{}", hex(&random::<8>())))
}

#[test]
fn a_device_pairs_controls_shares_and_sends() {
    let root = scratch();
    let (here, there) = (open(&root.join("here")), open(&root.join("there")));
    let (link, other) = (here.link(), there.link());

    link.show_code().unwrap();
    let showing = link.view().pairing.unwrap();
    assert!(showing.link.contains(&format!("&c={}&", showing.code)));
    let (_, port) = showing.address.rsplit_once(':').unwrap();
    let address = format!("127.0.0.1:{port}");
    let wrong = if showing.code == "100000" {
        "100001"
    } else {
        "100000"
    };
    assert!(other.pair(&address, wrong).is_err());
    other.pair(&address, &showing.code).unwrap();
    assert_eq!(link.view().pairing, None);
    let id_here = other.view().devices[0].id.clone();
    let id_there = link.view().devices[0].id.clone();
    assert_eq!(other.view().devices.len(), 1);

    other.look(&id_here).unwrap();
    other.control(&id_here, "pause").unwrap();
    assert!(other.control(&id_here, "explode").is_err());

    own_library::toggle_liked(here.online(), liked("dQw4w9WgXcQ"));
    own_library::toggle_liked(there.online(), liked("9bZkp7q19f0"));
    // Sharing is off: ours still arrives there, theirs doesn't come back.
    let refused = other.sync(&id_here).unwrap_err().to_string();
    assert!(refused.contains("sharing is off"), "{refused}");
    assert_eq!(own_library::read(here.online()).liked.len(), 2);
    link.set_share(true);
    other.sync(&id_here).unwrap();
    assert_eq!(own_library::read(there.online()).liked.len(), 2);

    let song = root.join("sent song.mp3");
    let bytes: Vec<u8> = (0..300_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(&song, &bytes).unwrap();
    let refused = other.send(&id_here, std::slice::from_ref(&song));
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("file sharing is off")
    );
    link.set_receive(true);
    assert_eq!(other.send(&id_here, &[song]).unwrap(), 1);
    let arrived = root.join("here/Music/Local Music/sent song.mp3");
    assert_eq!(std::fs::read(arrived).unwrap(), bytes);
    assert_eq!(link.view().received, 1);

    link.remove(&id_there);
    assert!(link.view().devices.is_empty());
    let forgotten = other.look(&id_here).unwrap_err().to_string();
    assert!(forgotten.contains("no longer knows"), "{forgotten}");
    link.set_receive(false);
    drop((here, there));
    let _ = std::fs::remove_dir_all(root);
}
