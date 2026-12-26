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
rm -f "$app"/study_*.wav "$app/album.tsv"
plutil -replace UIBackgroundModes -json '["audio"]' "$app/Info.plist"
plutil -replace CFBundleShortVersionString -string "0.1.0" "$app/Info.plist"
plutil -replace CFBundleVersion -string "2" "$app/Info.plist"
plutil -replace NSAppleMusicUsageDescription -string \
    "Girabrani uses your Apple Music library to import your playlists and play music." "$app/Info.plist"
cp bench/AppIcon.png "$app/AppIcon60x60@3x.png"
sips -z 120 120 bench/AppIcon.png --out "$app/AppIcon60x60@2x.png" >/dev/null
sips -z 152 152 bench/AppIcon.png --out "$app/AppIcon76x76@2x~ipad.png" >/dev/null
sips -z 167 167 bench/AppIcon.png --out "$app/AppIcon83.5x83.5@2x~ipad.png" >/dev/null
plutil -replace CFBundleIcons -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60"]}}' "$app/Info.plist"
plutil -replace 'CFBundleIcons~ipad' -json '{"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon76x76","AppIcon83.5x83.5"]}}' "$app/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"
