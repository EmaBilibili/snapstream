fn main() {
    tauri_build::build();

    // `tauri-build` embeds the Windows Common Controls v6 manifest only for `[[bin]]` targets
    // (`rustc-link-arg-bins`), leaving test binaries without it when linking comctl32 v6 symbols.
    // Emit the manifest dependency strictly for integration test binaries on Windows MSVC so it
    // never conflicts with `tauri-winres`'s embedded RT_MANIFEST resource on `[[bin]]` targets.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo::rustc-link-arg-tests=/MANIFEST:EMBED");
        println!(
            "cargo::rustc-link-arg-tests=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
