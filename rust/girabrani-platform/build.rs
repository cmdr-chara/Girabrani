use std::{env, path::PathBuf, process::Command};

fn xcode_path(args: &[&str]) -> PathBuf {
    let result = Command::new("xcrun")
        .args(args)
        .output()
        .expect("Apple developer tools are required for the native player");
    assert!(result.status.success(), "xcrun failed for {args:?}");
    PathBuf::from(String::from_utf8(result.stdout).unwrap().trim())
}

fn main() {
    println!("cargo:rerun-if-changed=ios/AlbumPlayer.swift");
    println!("cargo:rerun-if-changed=apple/PlayerGlass.swift");
    println!("cargo:rerun-if-changed=apple/Stream.swift");
    println!("cargo:rerun-if-changed=apple/AppleMusic.swift");
    println!("cargo:rerun-if-changed=apple/NowPlaying.swift");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    println!("cargo:rerun-if-env-changed=IPHONEOS_DEPLOYMENT_TARGET");
    let ios = env::var("IPHONEOS_DEPLOYMENT_TARGET").unwrap_or_else(|_| "15.0".into());
    let mac = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "11.0".into());
    let (sdk, target) = match env::var("TARGET").unwrap().as_str() {
        "aarch64-apple-ios-sim" => ("iphonesimulator", format!("arm64-apple-ios{ios}-simulator")),
        "x86_64-apple-ios" => (
            "iphonesimulator",
            format!("x86_64-apple-ios{ios}-simulator"),
        ),
        "aarch64-apple-ios" => ("iphoneos", format!("arm64-apple-ios{ios}")),
        "aarch64-apple-darwin" => ("macosx", format!("arm64-apple-macosx{mac}")),
        "x86_64-apple-darwin" => ("macosx", format!("x86_64-apple-macosx{mac}")),
        _ => return,
    };
    let output = env::var("OUT_DIR").unwrap();
    let root = xcode_path(&["--sdk", sdk, "--show-sdk-path"]);
    let swiftc = xcode_path(&["--find", "swiftc"]);
    let swift_libs = swiftc.parent().unwrap().join("../lib/swift").join(sdk);
    let status = Command::new(swiftc)
        .arg("-sdk")
        .arg(&root)
        .arg("-target")
        .arg(target)
        .args(["-parse-as-library", "-emit-library", "-static", "-O"])
        .arg("apple/PlayerGlass.swift")
        .arg("apple/Stream.swift")
        .arg("apple/AppleMusic.swift")
        .arg(if sdk == "macosx" {
            "apple/NowPlaying.swift"
        } else {
            "ios/AlbumPlayer.swift"
        })
        .arg("-o")
        .arg(format!("{output}/libGirabraniPlayer.a"))
        .status()
        .expect("Unable to run swiftc");
    assert!(status.success(), "Swift player compilation failed");
    println!("cargo:rustc-link-search=native={output}");
    println!(
        "cargo:rustc-link-search=native={}/usr/lib/swift",
        root.display()
    );
    println!("cargo:rustc-link-search=native={}", swift_libs.display());
    println!("cargo:rustc-link-lib=static=GirabraniPlayer");
}
