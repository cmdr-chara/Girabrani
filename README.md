<p align="center">
  <img src="docs/images/vinyl.png" width="86" height="86" alt="">
</p>
<h1 align="center">Girabrani</h1>
<p align="center">A local music player with synced lyrics, three visual styles and a shared queue for friends.</p>
<p align="center">
  <a href="#desktop">Desktop</a> ·
  <a href="#android">Android</a> ·
  <a href="#ios-simulator">iOS simulator</a> ·
  <a href="https://cautious-jay-922.convex.site">Open web player</a>
</p>

| Home | Now playing | Synced lyrics |
| :---: | :---: | :---: |
| ![Home with Apertura and a row of artists](docs/images/home.webp) | ![Blue Hour with full-screen artwork and playback controls](docs/images/player.webp) | ![A line of Apertura highlighted as the track plays](docs/images/lyrics.webp) |

## Start listening

- On Android, tap **Link folder** on first launch or in **Library → Add music** to play songs from their original location. Keep that folder accessible. **Copy folder** saves a private copy, as does **Choose folder** on iOS. Girabrani also copies files when the Android provider cannot grant persistent, seekable access.
- Both mobile apps scan subfolders, import matching M3U and M3U8 playlists and let you pick individual files.
- On desktop, drag files, folders and playlists into the window, or use **Add music** to open files, scan a folder recursively or open an M3U or M3U8 playlist.
- Once a song is playing, click the **Mini player** icon in the desktop title bar to keep playback controls above other windows. Click the cover to return to Girabrani, or press Esc to close just the mini player.
- Seek on the waveform. Tap the album name below the controls to open the queue.
- In the queue, open **Search and organize** to find a song, see earlier, upcoming or manually added tracks, or sort just the upcoming songs. Reverse their order, alternate artists, or add up to ten other local songs by artist, album or genre. Clearing upcoming songs requires confirmation.
- In **Listening profile**, set yearly goals for plays, hours, distinct songs, artists and albums. Progress is compared with the fraction of the calendar year elapsed. Counts restart in January. Leave a target blank to disable it.
- Choose **Month** or **Year** for Replay. Browse past periods, preview up to five top songs, play the ranking or save it as a playlist. Artist positions are compared with the preceding calendar period when both have complete rankings. Older history has daily totals but no song breakdown. The library retains up to 100,000 song/day entries. Private sessions do not add plays.
- **Audio analysis** estimates BPM from the first two minutes when a beat is detectable. **Reduce center** attenuates material shared by both stereo channels, including centered instruments; it does not isolate vocals. Desktop crossfades support an optional equal-power curve and durations up to 15 seconds.
- Turn on **Skip silence in local files** in sound settings, or skip the current pause from **Audio analysis**. Once the local analysis is ready, pauses of at least 250 ms followed by audio are eligible. Automatic skipping is off by default and leaves the end of the song and A–B loop boundaries intact.
- Import LRC lyrics, tap a line to jump to it and follow individual words when the file includes their timing. Lyrics can also come from LRCLIB, if you turn the search on.
- In **Search**, type a phrase and choose **Lyrics**. Girabrani searches imported lyrics, embedded tags, enabled desktop sidecar files and previously cached lyrics when allowed. It never sends the phrase online. Select a match to play from the results.
- Combine rules in a smart playlist. Choose **Match all** for favorites rated at least four stars, for example, or **Match any** to combine two saved searches without duplicate songs.
- Open **Audio information** to see which playlists include a song. Select a playlist to open it.
- In the library’s sort menu, choose **Artist**, then set **Then by** to **Year**. Songs without a year come last for each artist. Sorting leaves the current queue alone.
- On desktop, **Sync the words** finds when each word is sung in songs whose lyrics lack it. It works on your computer, after a 441 MB download.
- Preview Liquid Glass, Material Glass and Miuix with the same song. The interface is available in English and Italian.

### Music services

Use the source picker in **Home** or **Search** to switch between Local (default), YouTube Music, Apple Music, TIDAL and Mixed. Press Enter or **Search online** to send a query to configured services in that view. Typing alone and the Lyrics filter stay local. Mixed keeps YouTube and Apple Music results in separate sections. Unique local matches with the same title, artist and a duration within two seconds appear first; provider results still open the official players. TIDAL is a separate view, not part of Mixed. Browsing never replaces the local playback queue.

Without signing in, search YouTube music videos with `GIRABRANI_YOUTUBE_API_KEY` or the Apple Music catalog with `GIRABRANI_APPLE_MUSIC_TOKEN` (developer token) in the app environment. `GIRABRANI_APPLE_STOREFRONT` defaults to `it`. Without these credentials, use the provider's web search button. Apple Music may offer previews in its player without a subscription; full catalog playback requires a subscription. These searches do not grant access to personal playlists.

Open **Playlists → Music services → My accounts** and select a provider to browse your playlists without pasting links. Connecting loads a read-only snapshot, not continuous sync. Girabrani keeps it in memory until you disconnect or quit. Reconnect to refresh it or renew an expired token. Disconnecting removes the local session, not the provider’s authorization or browser cookies. Revoke access in the provider's settings.

| Account | Setup | Playlists |
| --- | --- | --- |
| YouTube Music | Enable YouTube Data API v3 and configure OAuth consent for `youtube.readonly`. On [desktop](https://developers.google.com/identity/protocols/oauth2/native-app), set `GIRABRANI_YOUTUBE_CLIENT_ID` and, if required, `GIRABRANI_YOUTUBE_CLIENT_SECRET` for a Desktop app. On [Android](https://developer.android.com/identity/authorization), register `dev.cmdrchara.girabrani` and the SHA-1 of the signing certificate. On iOS use an OAuth access token. | Playlists owned by the signed-in YouTube channel, including private lists available to the API. Not the full YouTube Music catalog. Open or match to local files. |
| Apple Music | On macOS 12+ and iOS 15+, [enable MusicKit](https://developer.apple.com/documentation/musickit/using-automatic-token-generation-for-apple-music-api) for the signed app ID. Include `NSAppleMusicUsageDescription` in the final app bundle. Manual access requires a developer token and the corresponding Music User Token. | Open library playlists in Apple Music or match to local files. |
| TIDAL | Enter a [user OAuth access token](https://developer.tidal.com/documentation/api-sdk/api-sdk-authorization) with `playlists.read` and `r_usr`, plus `search.read` for catalog search, not client credentials. | Browse owned playlists and search tracks separately. Open them in the official player or TIDAL. No API transfer to local or other services. Review [TIDAL's approval requirements](https://developer.tidal.com/documentation/guidelines/guidelines-developer-guidelines-3_0) before distribution. |

After connecting YouTube, select a playlist, **Liked videos** (all YouTube categories), or **Search YouTube** (music category). Searches run only on submit. Results show up to ten videos per page with thumbnails, titles, channels and durations when available. Select a video to request playback in the visible official player, or use its arrow to open YouTube externally. The provider may require another tap or separate sign-in. Videos that disallow embedding open externally; inaccessible entries stay disabled. Browsing doesn't update likes or change the local queue.

Choose **Use a token** for manual authorization when available. Paste only the raw token in the masked field, never a password, refresh token or private signing key. Don't bundle credentials in the app. API tokens are not passed to players. The provider may require separate sign-in or a subscription, restrict private playback, or offer only previews.

Alternatively paste an HTTPS link from YouTube Music, YouTube, Apple Music or TIDAL. Nothing is sent until you choose an action. The official player opens inside Girabrani on macOS, iOS and Android. All desktop platforms can open the service externally. YouTube uses a visible video player. Remote audio isn't downloaded or added to the local queue.

With local music loaded, import a CSV, TSV or TXT export (up to 8 MiB, UTF-8 or UTF-16) with title and artist columns in English or Italian. Matching uses local file metadata, not display overrides. It ignores accents, case and repeated spaces, skips ambiguous, missing and repeated tracks, and opens a draft in source order. ID-only Takeout files lack the metadata required for offline matching. M3U and M3U8 still match by file reference.

For optional public playlist lookup by link, supply `GIRABRANI_YOUTUBE_API_KEY` (YouTube Data API v3) or `GIRABRANI_APPLE_MUSIC_TOKEN` (Apple Music developer token) in the running app's environment. Playlist requests fetch metadata only, up to 5,000 items and 100 pages. YouTube uses the video's owner channel as an artist hint; uploads with unrelated channel names may not match.

### Keyboard shortcuts

On Windows and Linux, use Ctrl instead of ⌘.

| Keys | Action |
| :--- | :--- |
| Space | Play or pause |
| ← and → | Move 5 seconds back or forward |
| ⌘← and ⌘→ | Previous or next song |
| ⌘F | Search |
| ⌘, | Settings |
| ⌘⇧M | Open or focus the mini player |

### About the demo

The native app starts with an empty library. The screenshots and the web player use fictional artists and releases.
The cover art and artist portraits are AI-generated. Girabrani [synthesizes eight instrumental tracks](rust/girabrani-audio/src/lib.rs)
and displays [original verses](rust/girabrani-library/src/lib.rs) in time with the music.

## Web player

[Open Girabrani](https://cautious-jay-922.convex.site), play the demo album and choose **Invite friends** to share a room.
Audio plays on the host’s device. Each browser can cast, change or withdraw one vote per round.
Rooms expire after six hours.

For example, if **Dune** gets three votes and **Cenere** gets two, **Dune** plays next.
Ties follow queue order. Voting starts fresh with each track.

The web player uses the eight demo tracks. Your personal library stays on your device.
[Convex](https://www.convex.dev/) synchronizes the queue and votes.

## Build from source

Girabrani is built in Rust with [Rune](https://github.com/anomalyco/rune).
Install [rustup](https://rustup.rs/) and the native build tools for your platform.
The workspace pins the Rust toolchain and Rune revision. The first build needs network access.

```sh
git clone https://github.com/cmdr-chara/Girabrani.git
cd Girabrani
```

Start each section from the repository root. Both mobile scripts use Python 3 to collect
dependency notices and use the app identifier `dev.cmdrchara.girabrani`.

### Desktop

<details>
<summary>Run the player and open local files</summary>

```sh
cd rust
cargo run --locked --release -p girabrani-ui
```

To open an audio file directly, run `cargo run --locked --release -p girabrani-ui -- --open "track.flac"`.

Start a song to enable media keys and system playback controls, even with the window in the background.
Girabrani shares the title, artist, album, cover and playback position with Now Playing on macOS,
System Media Transport Controls on Windows and MPRIS on Linux (requires a session bus).

Run `cargo test --locked --workspace` from the same directory to check all seven crates.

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

The debug APK is in `android/build/outputs/apk/debug/`. Run `ANDROID_ASSEMBLE_TASK=assembleRelease bash bench/android.sh` to create an unsigned release APK in `android/build/outputs/apk/release/`. Sign it with your Android signing key before installing.

</details>

### HarmonyOS

<details>
<summary>Build the experimental app for the OpenHarmony emulator (x86-64)</summary>

Install the OpenHarmony SDK, API 23, and [`oniro-app`](https://www.npmjs.com/package/@oniroproject/oniro-app). Start the [Oniro emulator](https://docs.oniroproject.org/device-development/developer-boards/emulator/), then run from `rust/`

```sh
rustup target add x86_64-unknown-linux-ohos
OHOS_SDK=~/setup-ohos-sdk/linux/23 bash bench/harmony.sh
```

The script applies `harmony/rune.patch` to a copy of Rune, because Rune has no HarmonyOS host yet. The HAP is in `harmony/entry/build/default/outputs/default/`. Emulators refuse unsigned apps: run `oniro-app sign harmony` once, without committing its changes to `harmony/build-profile.json5`, then build again. The keyboard, background playback and system media controls are not connected yet.

</details>

### iOS simulator

<details>
<summary>Build the experimental app on Apple Silicon</summary>

On a Mac with Xcode and the simulator SDK, run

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
