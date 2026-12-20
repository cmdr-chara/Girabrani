# Girabrani

A local music player built in Rust with [Rune](https://github.com/anomalyco/rune).
Open your own music or pick one of eight original tracks and start listening.

<p>
  <img src="rust/girabrani-ui/assets/blue-hour-thumb.png" alt="Blue Hour" width="15%">
  <img src="rust/girabrani-ui/assets/cenere-thumb.png" alt="Cenere" width="15%">
  <img src="rust/girabrani-ui/assets/dune-thumb.png" alt="Dune" width="15%">
  <img src="rust/girabrani-ui/assets/estate-thumb.png" alt="Estate" width="15%">
  <img src="rust/girabrani-ui/assets/faro-thumb.png" alt="Faro" width="15%">
  <img src="rust/girabrani-ui/assets/halo-thumb.png" alt="Halo" width="15%">
</p>

## The player

- Browse albums, artists, folders and playlists. On desktop, scan a folder recursively or open an M3U or M3U8 playlist.
- Seek on the waveform. Tap the album name below the controls to open the queue.
- Import LRC lyrics, tap a line to jump to it and follow individual words when the file includes their timing.
- Preview Liquid Glass, Material Glass and Miuix with the same song. The interface is available in English and Italian.

## Run on desktop

Install [rustup](https://rustup.rs/) and the native build tools for your platform.
The workspace pins the Rust toolchain and Rune revision. The first build needs network access.

```sh
git clone https://github.com/cmdr-chara/Girabrani.git
cd Girabrani/rust
cargo run --locked -p girabrani-ui
```

To open an audio file directly, run `cargo run --locked -p girabrani-ui -- --open "track.flac"`.
Run `cargo test --locked --workspace` from the same directory to check all seven crates.

## Mobile builds

Run these commands from `rust/`. Both scripts use Python 3 to collect dependency notices.

**Android 13+** · Install JDK 21, Android SDK platform 37 and NDK 28.2.13676358.
Set `ANDROID_HOME` to the SDK path. The default target is ARM64.

```sh
rustup target add aarch64-linux-android
bash bench/android.sh
```

The debug APK is in `android/build/outputs/apk/debug/`. The Kotlin host connects Rune to Android and Media3.

**iOS simulator** · On an Apple Silicon Mac with Xcode and the simulator SDK, run

```sh
rustup target add aarch64-apple-ios-sim
bash bench/ios.sh
```

The experimental simulator bundle is at `target/ios/Girabrani.app`. Both mobile builds use `dev.cmdrchara.girabrani`.

## Girabrani Live

Play the demo album in a browser and choose **Invite friends** to share a room.
Audio plays on the host’s device. Each browser can cast, change or withdraw one vote per round.
The highest vote count picks the next song. Ties follow the original queue order.
Rooms expire after six hours.

The web player uses the eight generated tracks. Your personal library stays on your device.
A [Mastra](https://mastra.ai/) workflow runs the Rust audio generator and FFmpeg at build time.
[Convex](https://www.convex.dev/) synchronizes the queue and votes.

### Try a room locally

Install Node.js 24, npm and FFmpeg alongside Rust. From the repository root, run

```sh
cd live
npm ci
npm run album
CONVEX_AGENT_MODE=anonymous npm run backend
```

Once Convex is ready, run `npm run dev` in another terminal in `live/`.
Open the address Vite prints, start playback and paste the invite link into a private
browser window on the same computer to vote as a guest.

For a web build, set `VITE_CONVEX_URL` to the backend the browsers can reach and run
`npm run build` from `live/`. This regenerates the album, checks TypeScript and writes
the static site to `live/dist/`.

## License

Girabrani is source-available. See the [license](LICENSE) for personal use,
contribution and distribution terms. Third-party components retain their own
licenses, including the [AutoEQ catalog](rust/girabrani-ui/autoeq/autoeq-NOTICE.txt),
[Liquid Rune](rust/girabrani-ui/LiquidRune-LICENSE.txt) and [Paper Shaders](licenses/paper-shaders-LICENSE.txt).
