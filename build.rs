//! Puts the icon, version info and manifest into the exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico")
        .set_manifest_file("assets/app.manifest")
        .set("ProductName", "BatteryTray")
        .set("FileDescription", "BatteryTray");
    res.compile()
        .expect("the Windows SDK resource compiler (rc.exe) is needed");
}
