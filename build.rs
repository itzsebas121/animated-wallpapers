fn main() {
    println!("cargo:rerun-if-changed=assets");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon_with_id("assets/icon.ico", "1");
        r.set_manifest_file("assets/app.manifest");
        r.set("ProductName", "Animated Wallpapers");
        r.set("FileDescription", "Animated Wallpapers");
        r.compile().expect("could not compile the resources");
    }
}
