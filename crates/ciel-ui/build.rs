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
    println!("cargo::rerun-if-changed=assets/brand/snow-original.png");
    let folder = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let icon = format!("{folder}/icon.ico");
    // The default "Snow" icon. The one chosen in Settings goes on the shortcuts.
    println!("cargo::rerun-if-changed=src/ico.rs");
    let art = image::open("assets/brand/snow-original.png").expect("the icon should be there");
    let sizes = ico::ico(&art).expect("the icon should convert");
    std::fs::write(&icon, sizes).expect("the icon should be written");
    winresource::WindowsResource::new()
        .set_icon(&icon)
        .set("ProductName", "Ciel")
        .set("FileDescription", "Ciel")
        .set("CompanyName", "haze")
        .compile()
        .expect("the Windows details should compile");
}
