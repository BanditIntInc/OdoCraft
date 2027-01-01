//! Gives the Windows program file its icon.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/logo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/logo.ico").set("ProductName", "OdoCraft").set("FileDescription", "OdoCraft");
    // Without the tool that packs icons the program still builds, just with a plain icon.
    if let Err(e) = r.compile() {
        println!("cargo:warning=the program file gets no icon: {e}");
    }
}
