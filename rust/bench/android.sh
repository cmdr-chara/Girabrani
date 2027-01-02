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
rune_dir=$(cargo metadata --locked --format-version 1 --filter-platform "$target" | python3 bench/mobile_assets.py android)
# Isolate the Android scroll deadline adjustment from other targets and the Cargo cache.
android_rune=$(python3 bench/android_rune.py "$rune_dir")
cargo build --locked --release --lib -p girabrani-ui --target "$target" --target-dir target/mobile \
    --config "paths=['$android_rune']"
mkdir -p "target/android/jniLibs/$abi"
cp "target/mobile/$target/release/libgirabrani_ui.so" "target/android/jniLibs/$abi/"
../gradlew -p android -PruneDir="$PWD/$android_rune" -PprobeAbi="$abi" "${ANDROID_ASSEMBLE_TASK:-assembleDebug}" "$@"
