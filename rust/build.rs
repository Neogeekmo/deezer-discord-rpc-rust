fn main() {
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=rust/assets/app.ico");
        winresource::WindowsResource::new()
            .set_icon("rust/assets/app.ico")
            .set("ProductName", "Deezer Discord RPC")
            .compile()
            .expect("Impossible d'intégrer l'icône Windows");
    }
}
