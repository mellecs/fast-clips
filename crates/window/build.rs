fn main() {
    // Para que WebKit use las funciones de `smooth.rs` y no las de libdrm.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux") {
        for name in [
            "drmModeGetConnector",
            "drmModeGetConnectorTypeName",
            "drmModeGetEncoder",
            "drmWaitVBlank",
        ] {
            println!("cargo:rustc-link-arg-bins=-Wl,--export-dynamic-symbol={name}");
        }
    }
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        const ICON: &str = "../../assets/icon.ico";
        println!("cargo:rerun-if-changed={ICON}");
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .set("ProductName", "fastclips")
            .set("FileDescription", "fastclips")
            .compile()
            .expect("el icono se puede incluir");
    }
}
