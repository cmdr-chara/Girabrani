fn main() {
    println!("cargo:rerun-if-changed=../../docs/images/vinyl.png");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_icon();
    }
}

#[cfg(windows)]
fn embed_icon() {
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
    fs::write(&rc, format!("1 ICON \"{path}\"\n")).unwrap();
    embed_resource::compile_for(rc, ["girabrani-ui"], embed_resource::NONE)
        .manifest_required()
        .expect("compile the Girabrani application icon");
}
