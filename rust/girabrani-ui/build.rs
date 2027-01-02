fn main() {
    // Keep the entire YouTube transport, queue and lyrics behind one capability.
    println!("cargo:rustc-check-cfg=cfg(youtube_player)");
    if matches!(
        std::env::var("CARGO_CFG_TARGET_OS").as_deref(),
        Ok("macos" | "ios" | "android" | "windows" | "linux")
    ) && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("ohos")
    {
        println!("cargo:rustc-cfg=youtube_player");
    }
    println!("cargo:rerun-if-changed=../../docs/images/vinyl.png");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // Cargo runs a standalone executable. Give it the privacy key normally
        // supplied by an app bundle, and keep macOS 11 launchable without MusicKit.
        let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rerun-if-changed=Info.plist");
        println!(
            "cargo:rustc-link-arg-bin=girabrani-ui=-Wl,-sectcreate,__TEXT,__info_plist,{root}/Info.plist"
        );
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,MusicKit");
        // The Swift playback bridge imports @rpath/libswift_Concurrency.dylib.
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }
}

#[cfg(windows)]
fn embed_windows_resources() {
    use std::{env, fs, path::PathBuf};

    // Explorer reads the executable's resources even before the window exists.
    // A 256px ICO entry can hold the original PNG verbatim (zero width/height).
    let png = include_bytes!("../../docs/images/vinyl.png");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = out.join("girabrani.ico");
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend_from_slice(png);
    fs::write(&icon, ico).unwrap();
    let rc = out.join("girabrani.rc");
    let path = icon.to_str().unwrap().replace('\\', "/");
    // Task Manager uses the file description for the app, independently of
    // the window title. Keep the executable name stable for window capture.
    let version = env!("CARGO_PKG_VERSION");
    let numbers = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ",",
        env!("CARGO_PKG_VERSION_MINOR"),
        ",",
        env!("CARGO_PKG_VERSION_PATCH"),
        ",0"
    );
    let resources = format!(
        r#"1 ICON "{path}"

1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004L
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "Girabrani\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "InternalName", "Girabrani\0"
            VALUE "OriginalFilename", "girabrani-ui.exe\0"
            VALUE "ProductName", "Girabrani\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );
    fs::write(&rc, resources).unwrap();
    embed_resource::compile_for(rc, ["girabrani-ui"], embed_resource::NONE)
        .manifest_required()
        .expect("compile the Girabrani application resources");
}
