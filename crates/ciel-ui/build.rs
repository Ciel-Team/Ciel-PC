#[cfg(windows)]
#[path = "src/ico.rs"]
mod ico;

fn main() {
    #[cfg(windows)]
    windows_details();
}

/// The icon and names Windows shows for the program itself.
#[cfg(windows)]
fn windows_details() {
    let folder = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    println!("cargo::rerun-if-changed=src/ico.rs");
    let write = |name: &str, picture: &str| {
        let picture = format!("assets/brand/{picture}.png");
        println!("cargo::rerun-if-changed={picture}");
        let art = image::open(picture).expect("the icon should be there");
        let sizes = ico::ico(&art).expect("the icon should convert");
        let file = format!("{folder}/{name}");
        std::fs::write(&file, sizes).expect("the icon should be written");
        file
    };
    // The installer's.
    write("icon.ico", "snow-original");
    // Built into the program. The one chosen in Settings goes on the shortcuts and the volume
    // mixer; this is what Windows shows where it won't take that one.
    let icon = write("program.ico", "black-on-white-rounded");
    // Windows numbers the file 3.0.0.8: the version, then the version code.
    println!("cargo::rerun-if-env-changed=CIEL_VERSION_CODE");
    let part = |name: &str| -> u64 {
        let set = std::env::var(name).expect("cargo sets the version");
        set.parse().expect("a number")
    };
    let number = part("CARGO_PKG_VERSION_MAJOR") << 48
        | part("CARGO_PKG_VERSION_MINOR") << 32
        | part("CARGO_PKG_VERSION_PATCH") << 16
        | part("CIEL_VERSION_CODE");
    winresource::WindowsResource::new()
        .set_icon(&icon)
        .set_version_info(winresource::VersionInfo::FILEVERSION, number)
        .set("ProductName", "Ciel")
        .set("FileDescription", "Ciel")
        .set("CompanyName", "haze")
        .compile()
        .expect("the Windows details should compile");
}
