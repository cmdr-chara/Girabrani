<p align="center">
  <img src="docs/images/vinyl.png" width="112" height="112" alt="">
</p>

<h1 align="center">Girabrani</h1>

<p align="center">
  A local music player for desktop and mobile with word-synced lyrics, headphone EQ and listening history.
</p>

<p align="center">
  <strong><a href="https://github.com/cmdr-chara/Girabrani/releases/latest">Download Girabrani</a></strong> ·
  <a href="https://cautious-jay-922.convex.site">Play the web demo</a> ·
  <a href="#features">Features</a> ·
  <a href="#start-listening">Start listening</a> ·
  <a href="#music-services">Music services</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

[![Girabrani on desktop with the cover of Apertura by Luce beside the current lyric, “un filo di sole.”](docs/images/desktop.webp)](https://github.com/cmdr-chara/Girabrani/releases/download/v0.1.0/Girabrani-Turntable-EN.mp4)

<p align="center">
  <a href="https://github.com/cmdr-chara/Girabrani/releases/download/v0.1.0/Girabrani-Turntable-EN.mp4"><strong>Turntable</strong> · Watch the 32-second film</a> · English, 1080p MP4
</p>

## Features

| Playback and sound | Lyrics and library |
| :--- | :--- |
| **Vinyl and artwork** · Spin a record on the turntable or let the cover fill the screen. | **Word sync** · Tap a line to seek, follow Japanese lyrics with romaji or generate word timings locally on desktop. |
| **Headphone EQ** · Choose from over 6,000 AutoEQ profiles and apply the tuning to a 10-band equalizer. | **Replay** · See how your listening changed month by month and save your top songs as a playlist. |
| **Playback** · Loop a passage, skip silence or crossfade between songs on desktop. | **Lyric search** · Find a song offline by typing a line you remember. |
| **Queue** · Alternate artists or add more tracks from the same album. | **Smart playlists** · Combine favorites, star ratings and saved searches. |

<p align="center">
  <img src="docs/images/player.webp" width="31%" alt="Liquid Glass Vinyl player with Blue Hour on the turntable">
  <img src="docs/images/lyrics.webp" width="31%" alt="Miuix with synced Japanese lyrics and romaji over the cover of Apertura">
  <img src="docs/images/replay.webp" width="31%" alt="Material Glass yearly Replay with a monthly chart and the most played songs">
</p>
<p align="center">
  <sub>Vinyl in Liquid Glass · Synced lyrics in Miuix · Replay in Material Glass</sub>
</p>

<details>
<summary>See Home, queue controls and search across music services</summary>

<p align="center">
  <img src="docs/images/home.webp" width="31%" alt="Home with Blue Hour and recently played songs">
  <img src="docs/images/queue.webp" width="31%" alt="Queue with a drag handle beside each song and six songs up next">
  <img src="docs/images/search.webp" width="31%" alt="Demo search for Luce across YouTube Music, Apple Music and local files">
</p>

</details>

## Start listening

The native app starts with an empty library. Choose **Add music** to bring in your own files.
The interface is available in English and Italian.

| Platform | Install and add your music |
| :--- | :--- |
| [macOS](#desktop) · Apple Silicon | Extract the ZIP and open **Girabrani-Setup**. The app is ad hoc signed. Drag music into the window. |
| [Windows](#desktop) · x64 | Run the setup EXE and open Girabrani from Start. Drop files, folders or M3U/M3U8 playlists into the window. |
| [Linux](#desktop) · x86-64 | Run `chmod +x Girabrani-Setup-linux-x86_64` and then `./Girabrani-Setup-linux-x86_64`. Scan a folder from **Add music**. |
| [Android 13+](#android) · ARM64 | Install the signed APK. Choose **Link folder** to play files in place or **Copy folder** to keep a private copy. |
| [iOS simulator](#ios-simulator) · Apple Silicon | Extract the ZIP and drag the app onto a running Simulator. Use **Choose folder** to copy songs into the app. |
| [OpenHarmony](#harmonyos) · Oniro x86-64 | Install the development-signed HAP on the emulator. Import files with the system picker. This experimental port still lacks keyboard input, background playback and system media controls. |
| [Web player](#web-player) | [Open the demo](https://cautious-jay-922.convex.site) and invite friends to vote on the next track. |

In the desktop setup, select **Change** to choose a parent folder. Setup creates **Girabrani** inside it (**Girabrani.app** on macOS). Updates apply to the copy you launch.

Girabrani checks GitHub for stable releases at startup. To check again, open **Settings → About Girabrani**.
On desktop, **Install** downloads the update, checks its size and SHA-256 digest, and applies it for the next launch.
Mobile and source builds link to the release page.

Android and iOS also accept individual files and scan subfolders for music and matching M3U/M3U8 playlists.
Android copies files when the provider cannot grant persistent access with seeking.

<details>
<summary><strong>Find a lyric and sync it to the music</strong></summary>

Import an LRC file to follow the current line and individual words when the file includes their timing.
**Search → Lyrics** looks through imported lyrics, embedded tags, enabled desktop sidecar files and allowed cached lyrics.
The search phrase stays on your device. Select a result to play the song.

If you enable LRCLIB and a song lacks word timings, Girabrani sends the title, artist, album and duration to look up lyrics.
A **Private session** disables these requests. On desktop, **Sync the words** estimates word timings locally after a one-time 441 MB model download.

</details>

<details>
<summary><strong>Organize the library and queue</strong></summary>

- Sort by **Artist**, then set **Then by** to **Year**. Songs with no year appear last for each artist. The queue keeps its order.
- In a smart playlist, use **Match all** for favorites rated at least four stars, or **Match any** to combine saved searches without duplicates.
- Open **Audio information** for a song to see every playlist that includes it. Select a playlist to open it.
- Tap the album name below the playback controls to open the queue. Use the search icon to filter earlier, upcoming or manually added songs.
- Drag a song by its handle or tap the handle to move it up or down. Swipe left and tap **Remove** to take a song out of the queue.
- Choose **More actions → Sort by** to sort upcoming songs. The same menu lets you reverse their order, alternate artists or add up to ten similar songs. Clearing upcoming songs requires confirmation.

</details>

<details>
<summary><strong>Set listening goals and explore Replay</strong></summary>

In **Listening profile**, set yearly goals for plays, hours or distinct songs, artists and albums. Progress follows the calendar year and resets in January. Leave a goal blank to disable it.

Choose **Month** or **Year** in Replay to preview up to five top songs. Artist rankings show changes from the previous period when both rankings are complete. The library keeps up to 100,000 song/day entries. Older history may contain only daily totals. Private sessions pause listening history and play counts.

</details>

<details>
<summary><strong>Adjust playback and analyze a track</strong></summary>

- Seek on the waveform. **Audio analysis** estimates BPM from the first two minutes when it detects a beat.
- Under **Sound → AutoEQ**, search for your headphones, download the matching profile and select **Apply to 10 bands**.
- In **Sound**, enable **Skip silence in local files**, or skip a single pause from **Audio analysis**. After analysis, pauses of at least 250 ms followed by audio qualify. Automatic skipping is off by default and respects track endings and A–B loop boundaries.
- **Reduce center** lowers sounds shared by both stereo channels, including centered instruments and vocals.
- Desktop crossfades support an equal-power curve and durations up to 15 seconds.

</details>

<details>
<summary><strong>Keyboard shortcuts and system media controls</strong></summary>

On Windows and Linux, use Ctrl instead of ⌘.

| Keys | Action |
| :--- | :--- |
| Space | Play or pause |
| ← and → | Move 5 seconds back or forward |
| ⌘← and ⌘→ | Previous or next song |
| ⌘F | Search |
| ⌘, | Settings |
| ⌘⇧M | Open or focus the mini player |
| Esc in the mini player | Close the mini player |

Start a song and click **Mini player** in the title bar to keep controls above other windows. Click the cover to return to the full player.
Media keys work even when Girabrani is in the background.
Girabrani shares the title, artist, album, cover and playback position with Now Playing on macOS,
System Media Transport Controls on Windows and MPRIS on Linux (requires a session bus).

</details>

## Web player

[Play the demo album](https://cautious-jay-922.convex.site) and choose **Invite friends** to let guests vote on the next track.
Audio plays on the host’s device. Each browser gets one vote per track change and can change or withdraw it.
Queue order breaks ties. [Convex](https://www.convex.dev/) synchronizes votes and the queue for six hours.

The demo uses [eight synthesized instrumentals](rust/girabrani-audio/src/lib.rs) and [original verses](rust/girabrani-library/src/lib.rs).
The artists and releases in the screenshots and web player are fictional. The cover art and portraits are AI-generated.
Your personal library stays on your device.

## Music services

**Home** and **Search** start with local files. Choose YouTube Music, Apple Music, TIDAL or Mixed to browse other sources.
Press Enter or **Search online** to submit a query. Typing and lyric searches stay local.

Select the artist under the song title in the player to see their local tracks. Opening an artist page also searches connected Apple Music, YouTube Music and TIDAL accounts by artist name. A **Private session** keeps artist browsing local.

| Service | What you can do |
| :--- | :--- |
| YouTube Music | Search music videos, browse your channel’s playlists and liked videos, and match playlists to local files. |
| Apple Music | Search the catalog, open library playlists in Apple Music and match tracks to local files. |
| TIDAL | Browse your playlists and search tracks in a separate view. Girabrani opens tracks in the official player and leaves TIDAL playlists on the service. |

<details>
<summary><strong>Open a link or search a catalog</strong></summary>

Paste an HTTPS link from YouTube Music, YouTube, Apple Music or TIDAL. Girabrani waits for you to choose an action.
Official players open inside Girabrani on macOS, iOS and Android. All desktop platforms can open links externally.
Streaming leaves your files and playback queue untouched. Providers may require a separate sign-in, another tap or a subscription. Apple Music may offer previews.

For catalog search without signing in, set the corresponding environment variable before starting the app.

- YouTube Data API v3 uses `GIRABRANI_YOUTUBE_API_KEY`.
- Apple Music uses a developer token in `GIRABRANI_APPLE_MUSIC_TOKEN`. The storefront defaults to `it`. Set `GIRABRANI_APPLE_STOREFRONT` to change it.

Without these credentials, use the provider’s web search button. **Mixed** groups YouTube and Apple Music results separately.
Unique local matches appear first when the title and artist match and the durations differ by at most two seconds.

</details>

<details>
<summary><strong>Connect an account for personal playlists</strong></summary>

Open **Playlists → Music services → My accounts**. Girabrani keeps a read-only snapshot in memory until you disconnect or quit.
Reconnect to refresh it or renew an expired token. Disconnecting ends the local session. Browser cookies and account permissions remain with the provider. Revoke access in the provider’s settings.

- **YouTube Music** · On desktop builds configured for Google OAuth, select **Sign in with Google** and grant read-only access in your browser. To configure a build, enable YouTube Data API v3, add the `youtube.readonly` scope to the consent screen, and create a Google OAuth [Desktop app client](https://developers.google.com/identity/protocols/oauth2/native-app). Set `GIRABRANI_YOUTUBE_CLIENT_ID` and the matching `GIRABRANI_YOUTUBE_CLIENT_SECRET` in the build environment. Developers can also set the pair when launching the app. On [Android](https://developer.android.com/identity/authorization), register `dev.cmdrchara.girabrani` and the signing certificate’s SHA-1. On iOS and OpenHarmony use an OAuth access token.
- **Apple Music** · On macOS 12+ and iOS 15+, [enable MusicKit](https://developer.apple.com/documentation/musickit/using-automatic-token-generation-for-apple-music-api) for the signed app ID. Include `NSAppleMusicUsageDescription` in the app bundle. Manual access requires a developer token and the corresponding Music User Token.
- **TIDAL** · Use a [user OAuth token](https://developer.tidal.com/documentation/api-sdk/api-sdk-authorization) with `playlists.read` and `r_usr`. Add `search.read` for catalog search. Review [TIDAL’s approval requirements](https://developer.tidal.com/documentation/guidelines/guidelines-developer-guidelines-3_0) before distribution.

For **Use a token**, paste only the raw access token in the masked field. Keep passwords, refresh tokens and private signing keys out of that field. Keep credentials out of app bundles. Players never receive API tokens.

YouTube shows playlists owned by the signed-in channel, including private lists available to the API. **Liked videos** covers all categories.
**Search YouTube** returns up to ten music videos per page. Select a video for the visible official player or use the arrow to open YouTube.
Videos with embedding disabled open externally. Inaccessible entries stay disabled.

</details>

<details>
<summary><strong>Match a playlist export or public link to local files</strong></summary>

Load your music first. Import a CSV, TSV or TXT file up to 8 MiB, encoded in UTF-8 or UTF-16, with title and artist columns in English or Italian.
Girabrani compares file metadata, ignoring display overrides, accents, case and repeated spaces. It opens a draft in source order and skips ambiguous, missing and repeated tracks.
ID-only Takeout exports lack the metadata needed for matching. M3U and M3U8 use file references.

The catalog credentials above also enable public YouTube and Apple Music playlist lookup by link.
Requests fetch metadata for up to 5,000 items across 100 pages. YouTube uses the owner channel as an artist hint, so uploads under unrelated names may be skipped.

</details>

## Build from source

Girabrani is built in Rust with [Rune](https://github.com/anomalyco/rune).
Install [rustup](https://rustup.rs/) and the native build tools for your platform.
The workspace pins the Rust toolchain and Rune revision. The first build needs network access.

```sh
git clone https://github.com/cmdr-chara/Girabrani.git
cd Girabrani
```

Start each section from the repository root. The Android and iOS scripts use Python 3 to collect
dependency notices and use the app identifier `dev.cmdrchara.girabrani`.

### Desktop

```sh
cd rust
cargo run --locked --release -p girabrani-ui
```

To open an audio file directly, run `cargo run --locked --release -p girabrani-ui -- --open "track.flac"`.

Run `python3 bench/setup.py` from `rust/` to build the offline installer for your desktop OS.
For a stable release, collect the final desktop installers in `target/`, run `python3 bench/setup.py --manifest target/Girabrani-Setup-*` and upload `target/Girabrani-updates.json` alongside those installers on GitHub.

<details>
<summary>Run tests and benchmark the settings screen</summary>

Run `cargo test --locked --workspace` from the same directory to check the Rust workspace.

To measure Settings scrolling, pane changes and search at a simulated 200 Hz, run
`cargo run --locked --release -p girabrani-ui --features capture -- --bench-settings`.
The timings cover input and UI work before GPU rendering. Each frame has a 5 ms budget at 200 Hz.

</details>

### Android

<details>
<summary>Build a debug APK for Android 13+ (ARM64)</summary>

Install JDK 21, Android SDK platform 37 and NDK 28.2.13676358.
Set `ANDROID_HOME` to the SDK path. The default target is ARM64.

```sh
cd rust
rustup target add aarch64-linux-android
bash bench/android.sh
```

The debug APK is in `android/build/outputs/apk/debug/`.
For an x86-64 emulator, install the `x86_64-linux-android` Rust target and run `ANDROID_ABI=x86_64 bash bench/android.sh`.

Run `ANDROID_ASSEMBLE_TASK=assembleRelease bash bench/android.sh` to create an unsigned release APK in `android/build/outputs/apk/release/`. Sign it with your Android signing key before installing.

</details>

### HarmonyOS

<details>
<summary>Build the experimental OpenHarmony HAP (x86-64 or ARM64)</summary>

Install the OpenHarmony SDK (API 23) and the [Oniro CLI](https://github.com/eclipse-oniro4openharmony/oniro-app-builder#readme) with its command-line tools. The CLI requires Node.js 20+ and signing requires a JDK.
Start the [Oniro emulator](https://docs.oniroproject.org/device-development/developer-boards/emulator/) and set `OHOS_SDK` to the API 23 directory containing `native/`.

```sh
cd rust
rustup target add x86_64-unknown-linux-ohos
bash bench/harmony.sh
```

To build the ARM64 HAP for a compatible OpenHarmony device, install the `aarch64-unknown-linux-ohos` Rust target and run `bash bench/harmony.sh arm64-v8a`. Device installation requires signing for the target device.

The script applies `harmony/rune.patch` to a copy of Rune, because Rune has no HarmonyOS host yet. The HAP is in `harmony/entry/build/default/outputs/default/`. For emulator signing, run `oniro-app sign harmony` once, without committing its changes to `harmony/build-profile.json5`, then build again.

</details>

### iOS simulator

<details>
<summary>Build the experimental app on Apple Silicon</summary>

On a Mac with Xcode and the simulator SDK, build the bundle with the following commands.

```sh
cd rust
rustup target add aarch64-apple-ios-sim
bash bench/ios.sh
```

The simulator bundle is at `target/ios/Girabrani.app`.

</details>

### Web

<details>
<summary>Try a shared room locally</summary>

Install Node.js 24, npm and FFmpeg alongside Rust. A [Mastra](https://mastra.ai/) workflow
runs the Rust audio generator and FFmpeg to prepare the web album.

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

With a Convex cloud project configured in `live/`, run `npm run deploy` to publish
the room functions and the web player together. Convex Static Hosting supplies
the production backend URL during the build.

</details>

## License

Girabrani is source-available. See the [license](LICENSE) for personal use,
contribution and distribution terms. Third-party components retain their own
licenses, including the [AutoEQ catalog](rust/girabrani-ui/autoeq/autoeq-NOTICE.txt),
[Paper Shaders](licenses/paper-shaders-LICENSE.txt), the optional
[IPADIC dictionary](licenses/ipadic-NOTICE.txt) and the optional
[word sync models](licenses/word-sync-NOTICE.txt), which are for noncommercial use only.
