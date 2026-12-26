#!/usr/bin/env bash
# Build the native library and package it as a HarmonyOS HAP.
set -euo pipefail
cd "$(dirname "$0")/.."
native=${OHOS_SDK:?Set OHOS_SDK to an OpenHarmony SDK, API 23}/native
arch=x86_64
target=$arch-unknown-linux-ohos
work=$PWD/target/harmony
mkdir -p "$work/bin"

for name in clang clang++; do
    printf '#!/bin/sh\nexec "%s" --target=%s --sysroot="%s" -D__MUSL__ "$@"\n' \
        "$native/llvm/bin/$name" "$arch-linux-ohos" "$native/sysroot" > "$work/bin/$arch-$name"
    chmod +x "$work/bin/$arch-$name"
done
export "CARGO_TARGET_X86_64_UNKNOWN_LINUX_OHOS_LINKER=$work/bin/$arch-clang"
# Fail here instead of letting the loader discover missing symbols on first launch.
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_OHOS_RUSTFLAGS="-C link-arg=-Wl,-z,defs"
export "CC_${arch}_unknown_linux_ohos=$work/bin/$arch-clang"
export "CXX_${arch}_unknown_linux_ohos=$work/bin/$arch-clang++"
export "AR_${arch}_unknown_linux_ohos=$native/llvm/bin/llvm-ar"

# CMake dependencies (AWS-LC and Opus) otherwise pick macOS ar for ELF objects.
printf 'set(OHOS_ARCH %s)\ninclude("%s/build/cmake/ohos.toolchain.cmake")\n' \
    "$arch" "$native" > "$work/ohos.cmake"
export "CMAKE_TOOLCHAIN_FILE_${arch}_unknown_linux_ohos=$work/ohos.cmake"

# Rune has no HarmonyOS host, so this build uses a patched copy of the pinned revision.
url=https://github.com/anomalyco/rune
rev=$(sed -n 's/^rune = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
# It stays out of this folder, where Cargo would take it for a part of this workspace.
rune=${XDG_CACHE_HOME:-$HOME/.cache}/girabrani/rune
if [ ! -d "$rune/.git" ]; then
    mkdir -p "$rune"
    git init -q "$rune"
fi
if ! git -C "$rune" cat-file -e "$rev" 2>/dev/null; then
    git -C "$rune" fetch -q --depth 1 "$url" "$rev"
fi
git -C "$rune" checkout -qf --detach "$rev"
git -C "$rune" clean -qfd
git -C "$rune" apply "$PWD/harmony/rune.patch"

# Cargo rewrites the lock file for the patched crates; the other platforms need the original.
cp Cargo.lock "$work/Cargo.lock"
trap 'cp "$work/Cargo.lock" Cargo.lock' EXIT
cargo build --profile perf --lib -p girabrani-ui --target "$target" --target-dir "$work/build" \
    --config "patch.'$url'.rune.path='$rune/crates/rune'" \
    --config "patch.'$url'.rune-time.path='$rune/crates/rune-time'" \
    --config "patch.'$url'.rune-media-av.path='$rune/crates/rune-media-av'"
mkdir -p "harmony/entry/libs/$arch"
"$native/llvm/bin/llvm-strip" -o "harmony/entry/libs/$arch/libgirabrani_ui.so" \
    "$work/build/$target/perf/libgirabrani_ui.so"
"${ONIRO_APP:-oniro-app}" build harmony
