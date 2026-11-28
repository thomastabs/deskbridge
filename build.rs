//! Embeds the app icon and version details in the Windows exe, so Explorer,
//! the Start menu, Windows Search and Settings > Apps all show them.

fn main() {
    println!("cargo:rerun-if-changed=assets/deskbridge.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/deskbridge.ico");
        res.set("ProductName", "DeskBridge");
        res.set("FileDescription", "DeskBridge");
        res.set("CompanyName", "Tomás Taborda");
        res.set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {e}");
        }
    }
}
