fn main() {
    #[cfg(windows)]
    {
        if std::path::Path::new("assets/app.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/app.ico");
            res.set("ProductName", "Rust Wallpaper Engine");
            res.set("FileDescription", "Low-RAM Cyberpunk Wallpaper Engine in Rust");
            if let Err(e) = res.compile() {
                println!("cargo:warning=winresource failed: {}", e);
            }
        }
    }
}
