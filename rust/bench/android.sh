#!/usr/bin/env bash
# Build the native Rune library and package it with the Android host.
set -euo pipefail
cd "$(dirname "$0")/.."
ndk=${ANDROID_NDK_HOME:-"${ANDROID_HOME:?Set ANDROID_HOME}/ndk/28.2.13676358"}
toolchains=("$ndk"/toolchains/llvm/prebuilt/*)
abi=${ANDROID_ABI:-arm64-v8a}
case "$abi" in
    arm64-v8a) arch=aarch64 ;;
    x86_64) arch=x86_64 ;;
    *) echo "Unsupported Android ABI: $abi" >&2; exit 1 ;;
esac
target=$arch-linux-android
linker="${toolchains[0]}/bin/${target}33-clang"
export "CARGO_TARGET_$(echo "$arch" | tr '[:lower:]' '[:upper:]')_LINUX_ANDROID_LINKER=$linker"
export "CC_${arch}_linux_android=$linker"
export "AR_${arch}_linux_android=${toolchains[0]}/bin/llvm-ar"
cargo build --locked --release --lib -p girabrani-ui --target "$target" --target-dir target/mobile
mkdir -p "target/android/jniLibs/$abi" target/android/res/raw
cp "target/mobile/$target/release/libgirabrani_ui.so" "target/android/jniLibs/$abi/"
rm -f target/android/res/raw/tone.wav
cargo run --locked -q -p girabrani-audio --example audio -- target/tone.wav
cargo run --locked -q -p girabrani-audio --example album
rune_dir=$(cargo metadata --locked --format-version 1 --filter-platform "$target" | python3 bench/mobile_assets.py android)
../gradlew -p android -PruneDir="$rune_dir" -PprobeAbi="$abi" assembleDebug "$@"
