fn main() {
    println!("cargo:rerun-if-env-changed=BILIMUSIC_BUILD_NUMBER");
    println!("cargo:rerun-if-env-changed=TAURI_BILIMUSIC_BUILD_NUMBER");
    println!("cargo:rerun-if-changed=build-number.txt");
    let build = ["BILIMUSIC_BUILD_NUMBER", "TAURI_BILIMUSIC_BUILD_NUMBER"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_else(|| include_str!("build-number.txt").trim().into());
    let number: u32 = build.parse().expect("Invalid BILIMUSIC_BUILD_NUMBER");
    assert!(
        (1..=50).contains(&number) && number.to_string() == build,
        "BILIMUSIC_BUILD_NUMBER must be 1–50"
    );
    println!("cargo:rustc-env=BILIMUSIC_BUILD_NUMBER={number}");
    // NDK r27 defaults to 4 KiB pages. Align the ARM64 library for Android devices using 16 KiB pages.
    if std::env::var("TARGET").is_ok_and(|target| target == "aarch64-linux-android") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-z,max-page-size=16384");
    }
    // The app binary gets its side-by-side manifest from Tauri's resource library, but `cargo
    // test` links a bare test executable that still imports TaskDialogIndirect from comctl32 v6.
    // Without a manifest Windows binds comctl32 v5, which lacks that export, and every test dies
    // before main. Embedding a second manifest into the app binary is a duplicate resource, so
    // the test runner opts in through the environment instead of cargo's target scoping (which
    // cannot reach a lib test target).
    println!("cargo:rerun-if-env-changed=BILIMUSIC_WINDOWS_TEST_MANIFEST");
    if std::env::var_os("BILIMUSIC_WINDOWS_TEST_MANIFEST").is_some()
        && std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows")
    {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("tests-windows.manifest");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
    tauri_build::build()
}
