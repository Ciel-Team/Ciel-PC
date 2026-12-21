fn main() {
    slint_build::compile("ui/app.slint").expect("the screens should compile");
    #[cfg(windows)]
    windows_details();
}

/// The icon and names Windows shows for the program itself.
#[cfg(windows)]
fn windows_details() {
    println!("cargo::rerun-if-changed=assets/brand/snow-original.png");
    let folder = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let icon = format!("{folder}/icon.ico");
    // Snow, the usual Ciel icon; the one chosen in Settings is put on the shortcuts.
    image::open("assets/brand/snow-original.png")
        .expect("the icon should be there")
        .thumbnail(256, 256)
        .save(&icon)
        .expect("the icon should convert");
    winresource::WindowsResource::new()
        .set_icon(&icon)
        .set("ProductName", "Ciel")
        .set("FileDescription", "Ciel")
        .set("CompanyName", "haze")
        .compile()
        .expect("the Windows details should compile");
}
