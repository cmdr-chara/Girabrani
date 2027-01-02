<p align="center">
  <img src="docs/images/vinyl.png" width="80" height="80" alt="">
</p>

<h1 align="center">Girabrani</h1>

<p align="center">
  Play your local music on desktop and mobile. Drag the needle to seek or tap a lyric to jump to that line.
</p>

<p align="center">
  <strong><a href="#download">Download</a></strong> ·
  <a href="https://github.com/cmdr-chara/Girabrani/releases/download/v0.1.0/Girabrani-Turntable-EN.mp4">Watch Turntable (32s)</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="https://github.com/sponsors/cmdr-chara">Sponsor</a>
</p>

![Blue Hour by Echo Park in Turntable view. The needle shows the playback position on the record.](docs/images/turntable.webp)

## Download

| Download | Install |
| :--- | :--- |
| [macOS · Apple Silicon](https://github.com/cmdr-chara/Girabrani/releases/latest/download/Girabrani-Setup-macos-aarch64.zip) | Extract the ZIP and open **Girabrani-Setup**. The app is ad hoc signed and lacks Apple notarization. |
| [Windows · x64](https://github.com/cmdr-chara/Girabrani/releases/latest/download/Girabrani-Setup-windows-x86_64.exe) | Run the EXE, then open Girabrani from Start. |
| [Linux · x86-64](https://github.com/cmdr-chara/Girabrani/releases/latest/download/Girabrani-Setup-linux-x86_64) | Make the installer executable and run it. Requires glibc 2.35+ and ALSA. |
| [Android 13+ · ARM64](https://github.com/cmdr-chara/Girabrani/releases/latest) | Download the ARM64 APK from **Assets**. Open the signed APK on your phone and choose **Install**. |

<details>
<summary><strong>Run the Linux installer from a terminal</strong></summary>

In the folder where you saved the installer, run

```sh
chmod +x Girabrani-Setup-linux-x86_64
./Girabrani-Setup-linux-x86_64
```

</details>

<details>
<summary><strong>iOS and experimental OpenHarmony builds</strong></summary>

- **iOS 15+ · iPhone/iPad ARM64 · 0.3.0** · Download the [device IPA](https://github.com/cmdr-chara/Girabrani/releases/download/v0.3.0/Girabrani-0.3.0-ios-arm64.ipa). The IPA is unsigned and must be signed for your device before sideloading. Installation on physical hardware has not been tested.
- **OpenHarmony on Oniro x86-64** · Install the [development-signed HAP](https://github.com/cmdr-chara/Girabrani/releases/latest/download/Girabrani-OpenHarmony-x86_64.hap) on the emulator. Import files with the system picker. Keyboard input, background playback and system media controls are unavailable.

</details>

<details>
<summary><strong>Choose an install folder or update an existing copy</strong></summary>

On desktop, select **Change** in the installer to choose a parent folder. Setup creates **Girabrani** inside it (**Girabrani.app** on macOS).
To replace an earlier build, run setup again and choose the same parent folder. If you installed the Windows preview marked **1.1.0**, close Girabrani and run the latest stable installer manually because the preview considers the 0.x releases older versions.

Girabrani checks for newer stable versions at startup. To check manually, open **Settings → About Girabrani**.
On desktop, **Install** checks the minisign signature of the release manifest, downloads the update, checks its size and SHA-256 digest from that manifest, and updates the running copy for the next launch.
The signed update manifest for 0.3.0 covers Windows, Linux and macOS. If your copy opens GitHub instead of offering **Install**, use the installer above. Mobile and source builds link to the [release page](https://github.com/cmdr-chara/Girabrani/releases/latest).

</details>

## Start listening

Choose **Add music** to start your library. Girabrani is available in English and Italian.

- **Desktop** · Drop files, folders or M3U/M3U8 playlists into the window.
- **Android** · Tap **Music on this device** to add songs from Android’s media index without copying them. Girabrani requests audio access when you choose this option. Tap again to check for new songs. You can also use **Link folder** for a specific folder or **Copy folder** to keep a private copy. Girabrani copies files if the provider cannot grant persistent access with seeking.

Android and iOS also accept individual files and scan subfolders for music and matching playlists.

Play a song and select its cover to open **Turntable**, the default view. Drag the needle toward the center to move forward or toward the edge to rewind.
Open **Settings → Player** and select the preview to switch between **Classic**, **Vinyl**, **Full-screen artwork**, **Turntable** and **Fluid artwork**. The preview follows the current track and your display choices.

Turn on **Minimal mini player** for a round cover and three playback controls. The compact layout also applies to the separate desktop window. The in-app player shares the navigation bar’s Liquid Glass finish. Turn off **Liquid Glass on mini player** to keep the controls directly on the page.

In **Turntable** and **Vinyl**, drag the outer edge of the record clockwise to skip ahead or counterclockwise to rewind. A quarter turn moves six seconds. Release to seek. Swipe across the center to change tracks.

## Features

<p align="center">
  <img src="docs/images/player.webp" width="31%" alt="Blue Hour in the Vinyl view with Liquid Glass">
  <img src="docs/images/lyrics.webp" width="31%" alt="Miuix with synced Japanese lyrics and romaji over the cover of Apertura">
  <img src="docs/images/replay.webp" width="31%" alt="Material Glass yearly Replay with a monthly chart and the most played songs">
</p>
<p align="center">
  <sub>Vinyl in Liquid Glass · Synced lyrics in Miuix · Replay in Material Glass</sub>
</p>

<details>
<summary>More screenshots · Home, queue and search</summary>

<p align="center">
  <img src="docs/images/home.webp" width="31%" alt="Home with Blue Hour and recently played songs">
  <img src="docs/images/queue.webp" width="31%" alt="Queue with a drag handle beside each song and six songs up next">
  <img src="docs/images/search.webp" width="31%" alt="Demo search for Luce across YouTube Music, Apple Music and local files">
</p>

</details>

- **Lyrics** · Follow each word, read Japanese lyrics with romaji or find a song offline by typing a line you remember.
- **Sound** · Apply one of over 6,000 AutoEQ profiles to the 10-band equalizer. Loop a passage, skip silence or crossfade tracks on desktop.
- **Library** · Build smart playlists from ratings and saved searches. Select an artist to see local tracks and results from [connected services](#music-services).
- **Playlists** · Choose a grid or a list. In the playlist editor, enter a folder name or select an existing one. Clear the folder field to return the playlist to the top level.
- **Queue** · See where songs you added fit into the playing order and where the playlist resumes. Use **Play next** to move a song up or remove a queued song with **×**.
- **Replay** · Compare listening habits month by month and save your most played songs as a playlist.

<sub>The screenshots use fictional artists and releases. The cover art and portraits are AI-generated.</sub>

<details>
<summary><strong>Find a lyric and sync it to the music</strong></summary>

![Apertura by Luce in Classic view with the current line highlighted beside its cover.](docs/images/desktop.webp)

Import an LRC file to follow the current line and individual words when the file includes their timing.
If the file includes a translation or note at the same timestamp as a line, it appears beneath that line.
Use **Lyric translations and notes** in the player or desktop lyrics panel to hide it or bring it back. Girabrani remembers your choice on this device.

**Search → Lyrics** looks through imported lyrics, embedded tags, enabled desktop sidecar files and allowed cached lyrics.
The search phrase stays on your device. Select a result to play the song.

If you enable LRCLIB and a song lacks word timings, Girabrani sends the title, artist, album and duration to look up lyrics.
A **Private session** disables these requests. On desktop and mobile, **Sync the words** estimates word timings for the selected local song on your device after a one-time 441 MB model download.

</details>

<details>
<summary><strong>Organize the library and queue</strong></summary>

- Sort by **Artist**, then set **Then by** to **Year**. Songs with no year appear last for each artist. The queue keeps its order.
- In a smart playlist, use **Match all** for favorites rated at least four stars, or **Match any** to combine saved searches without duplicates.
- Open **Audio information** for a song to see every playlist that includes it. Select a playlist to open it.
- Open **Queue** in the player or the desktop side panel. Use the magnifying glass to search your library. Tap a result to play it now or the icon on its right to play it next. The rest of the queue keeps its order.
- To search just the queue, open **Manage** and use the magnifying glass to filter earlier, upcoming or manually added songs.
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

- In **Sound → Playback speed**, choose a preset from 0.75× to 2× or use **−** and **+** to adjust the speed in 0.05× steps.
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
| ⌘K | Search the library from the queue |
| ↑ and ↓ in queue search | Select a result |
| Enter or Shift+Enter in queue search | Play now or play next |
| Esc in queue search | Return to the queue |
| ⌘, | Settings |
| ⌘⇧M | Open or focus the mini player |
| ⌘⇧L | Show or hide the queue and lyrics panel when the window is wide enough |
| ← and → on the sidebar handle | Adjust the playlist sidebar width |
| Enter on the sidebar handle | Restore automatic width |
| Esc in the mini player | Close the mini player |

Drag the handle on the right edge of the playlist sidebar to resize it. Double-click the handle to restore automatic width. Use the arrow beside the queue and lyrics panel to close or reopen it.

Drag a local song onto a playlist in the sidebar to add it without interrupting playback. A checkmark means the song is already in the playlist. Smart playlists follow their rules and ignore drops.

Home hides **Up next** while the queue is visible on the right. Switch the panel to lyrics or close it to bring **Up next** back.

Start a song and click **Mini player** in the title bar to keep controls above other windows. Click the cover to return to the full player.
Media keys work even when Girabrani is in the background.
Girabrani shares the title, artist, album, cover and playback position with Now Playing on macOS,
System Media Transport Controls on Windows and MPRIS on Linux (requires a session bus).

</details>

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
YouTube Music videos open in Girabrani on desktop, iOS and Android. On desktop, you can also paste a video link into YouTube Music search and press Play. Use the arrow to open the video on YouTube instead.

Windows uses the WebView2 Runtime. Linux uses WebKitGTK 4.1 or 4.0, loaded only when you play a video. On X11 the video appears in the player. On Wayland a separate Girabrani window shows the video while the main window keeps the playback controls, queue and lyrics. If the web view is unavailable, choose **Open in YouTube Music**.

The other services' embedded players are available on macOS, iOS and Android. All desktop platforms can open links externally.
Streaming leaves your files and playback queue untouched. Providers may require a separate sign-in, another tap or a subscription. Apple Music may offer previews.

For catalog search without signing in, set the corresponding environment variable before starting the app.

- YouTube Data API v3 uses `GIRABRANI_YOUTUBE_API_KEY`.
- Apple Music uses a developer token in `GIRABRANI_APPLE_MUSIC_TOKEN`. The storefront defaults to `it`. Set `GIRABRANI_APPLE_STOREFRONT` to change it.

Without these credentials, use the provider’s web search button. **Mixed** groups YouTube and Apple Music results separately.
Unique local matches appear first when the title and artist match and the durations differ by at most two seconds.

</details>

<details>
<summary><strong>Connect an account for personal playlists</strong></summary>

Open **Playlists → Music services → My accounts**. Girabrani keeps the account session in memory until you disconnect or quit.
Reconnect to refresh it or renew an expired token. Disconnecting ends the local session. Browser cookies and account permissions remain with the provider. Revoke access in the provider’s settings.

- **YouTube Music** · On desktop builds configured for Google OAuth, select **Sign in with Google** and grant read-only access in your browser. To configure a build, enable YouTube Data API v3, add the `youtube.readonly` scope to the consent screen, and create a Google OAuth [Desktop app client](https://developers.google.com/identity/protocols/oauth2/native-app). Desktop sign-in uses PKCE. Set `GIRABRANI_YOUTUBE_CLIENT_ID` before compiling. If Google requires a client secret, set `GIRABRANI_YOUTUBE_EMBED_CLIENT_SECRET` to the matching **Desktop app** value at compile time. Anyone with the binary can recover this value. Keep it out of version control and never use a web client secret. For local testing, set `GIRABRANI_YOUTUBE_CLIENT_SECRET` at launch. A different client ID at launch uses only its own runtime secret. On [Android](https://developer.android.com/identity/authorization), register `dev.cmdrchara.girabrani` and the signing certificate’s SHA-1. On iOS and OpenHarmony use an OAuth access token.
- **Apple Music** · On macOS 12+ and iOS 15+, [enable MusicKit](https://developer.apple.com/documentation/musickit/using-automatic-token-generation-for-apple-music-api) for the signed app ID. Include `NSAppleMusicUsageDescription` in the app bundle. Manual access requires a developer token and the corresponding Music User Token.
- **TIDAL** · Use a [user OAuth token](https://developer.tidal.com/documentation/api-sdk/api-sdk-authorization) with `playlists.read` and `r_usr`. Add `search.read` for catalog search. Review [TIDAL’s approval requirements](https://developer.tidal.com/documentation/guidelines/guidelines-developer-guidelines-3_0) before distribution.

For **Use a token**, paste only the raw access token in the masked field. Keep passwords, refresh tokens and private signing keys out of that field. Keep credentials out of app bundles. Players never receive API tokens.

YouTube shows playlists owned by the signed-in channel, including private lists available to the API. **Liked videos** covers all categories.
**Search YouTube** returns up to ten music videos per page. Select a video for the visible official player or use the arrow to open YouTube.
Videos with embedding disabled open externally. Inaccessible entries stay disabled.

Choose **… → Likes and playlists** in the YouTube player or **…** beside a video in your account to change a like or add a song to a playlist. Open your own playlist to rename it or remove a specific entry. New playlists are private.

The first edit requires separate authorization for the same YouTube channel. Add the `youtube` scope to your Google consent configuration for editing. On platforms without Google sign-in, enter a token with that scope when prompted. Review the action and select **Confirm change** to update YouTube. Imported playlists are read-only. Mixes, listening history and the saved library open in YouTube Music.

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

<details>
<summary>Sign a stable release</summary>

Desktop updates install only when `Girabrani-updates.json` carries a valid signature from the release key.
The public key is compiled into the binary from `GIRABRANI_UPDATE_PUBKEY`; builds without it link to the release page and never install updates.

On `release/v0.3.0`, GitHub Actions runs separate signing jobs after the corresponding builds succeed.

- `android-arm64` contains the signed APK. The job uses `GIRABRANI_KEYSTORE_BASE64` (PKCS12, alias `girabrani`) and `GIRABRANI_KEYSTORE_PASSWORD`, then checks the certificate and 16 KB alignment.
- `desktop-updates` contains the manifest and its verified signature. The job uses `GIRABRANI_MINISIGN_KEY_BASE64` (base64 of the encrypted key file) and `GIRABRANI_MINISIGN_PASSWORD`.

For publication, use the signed APK, the three desktop installers and both manifest files from the same run. Configure the two desktop OAuth secrets in step 2 before building for distribution.

To build and sign manually:

1. Stable builds use the Ed25519 public key in `bench/girabrani-update.pub`. Keep the matching private key and password in protected storage. For an independent distribution, generate a separate key once with `minisign -G -E -p girabrani-update.pub -s ~/.minisign/girabrani-update.key` (Minisign 2). With Minisign 0.12, omit `-E`. Export the second line of your public key as `GIRABRANI_UPDATE_PUBKEY` for both building and signing.
2. On each build machine, set `GIRABRANI_YOUTUBE_CLIENT_ID` and `GIRABRANI_YOUTUBE_EMBED_CLIENT_SECRET` for the same Google **Desktop app** client. Both OAuth values will be recoverable from the installer. Run `python3 bench/setup.py --stable` to check these settings before compilation.
   A new key needs new builds: older installed copies keep trusting only the key they were built with.
3. On the signing machine, collect the final desktop installers in `target/` and run `python3 bench/setup.py --stable --manifest target/Girabrani-Setup-* --sign ~/.minisign/girabrani-update.key`.
   The script writes `target/Girabrani-updates.json`, signs it, and checks the signature against `GIRABRANI_UPDATE_PUBKEY`.
4. Upload the installers, `target/Girabrani-updates.json` and `target/Girabrani-updates.json.minisig` to the GitHub release.

If you edit the manifest after signing, sign it again. A missing, altered or foreign signature makes the update check fail.

</details>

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

## License

Girabrani is source-available. See the [license](LICENSE) for personal use,
contribution and distribution terms. Third-party components retain their own
licenses, including the [AutoEQ catalog](rust/girabrani-ui/autoeq/autoeq-NOTICE.txt),
[Paper Shaders](licenses/paper-shaders-LICENSE.txt), the optional
[IPADIC dictionary](licenses/ipadic-NOTICE.txt) and the optional
[word sync models](licenses/word-sync-NOTICE.txt), which are for noncommercial use only.
