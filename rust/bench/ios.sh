#!/usr/bin/env bash
# Assemble a standalone, ad hoc signed Apple Silicon simulator bundle.
set -euo pipefail
cd "$(dirname "$0")/.."
target=aarch64-apple-ios-sim
export IPHONEOS_DEPLOYMENT_TARGET=15.0
cargo build --locked -p girabrani-ui --bin girabrani-ui --target "$target"
rune_dir=$(cargo metadata --locked --format-version 1 --filter-platform "$target" | python3 bench/mobile_assets.py ios)
app="$PWD/target/ios/Girabrani.app"
bash "$rune_dir/../../scripts/ios-app" -p girabrani-ui --target sim --no-sign \
    --name Girabrani --bundle-id dev.cmdrchara.girabrani \
    --binary "$PWD/target/$target/debug/girabrani-ui" --out "$PWD/target/ios"
cp -R target/ios/assets/licenses "$app/"
cargo run --locked -q -p girabrani-audio --example album -- "$app"
plutil -replace UIBackgroundModes -json '["audio"]' "$app/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"
