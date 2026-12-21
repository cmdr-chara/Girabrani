# Hackathon log

- **Project:** Girabrani
- **Event:** Build Break
- **What it does:** Girabrani plays local music and lets friends vote on the next song in a shared web demo.
- **Live app:** https://cautious-jay-922.convex.site
- **Repo:** https://github.com/cmdr-chara/Girabrani
- **Frontend:** https://cautious-jay-922.convex.site
- **Convex deployment:** https://cautious-jay-922.convex.cloud
- **Components:** @convex-dev/static-hosting
- **Partner stack:** convex, mastra
- **Convex features:** schema, reactive queries, mutations, scheduled functions
- **Auth:** none
- **AI models:** none
- **Started:** 2026-12-20T21:41:17Z
- **Last updated:** 2026-12-21T01:16:43Z

## Partner evidence

- **Convex:** I store each room’s queue and votes, stream updates to listeners and schedule deletion after six hours (`live/convex/schema.ts`, `live/convex/rooms.ts`, `live/src/main.ts`).
- **Mastra:** I use a workflow as build tooling to render eight studies with Rust, encode each track and generate the web album with covers and waveforms (`live/album.mjs`, `rust/girabrani-audio/examples/live_album.rs`, `live/package.json`).

## Log

### Before Build Break

I originally planned to keep working on Girabrani, my existing music player
built with Kotlin and Compose.

### 2026-12-19 - local development

I decided to start a new music player from scratch in Rust, using Rune for
the interface. I began building the library and player UI locally.
The date comes from local file timestamps
(`rust/girabrani-core/src/lib.rs`, `rust/girabrani-ui/src/lib.rs`).

### 2026-12-20 - fa66101 in the original development repository

I made the first commit under the working name Ondivetro. Its timestamp is
the start date above. The new player reused the AutoEQ catalog and license
notices from my earlier player. I also adapted the liquid metal shader for Rune
(`rust/girabrani-ui/autoeq/`, `rust/girabrani-ui/src/look/metal.wgsl`).

Listeners could browse eight demo tracks, preview three styles and start
with a chosen song or import their own music
(`rust/girabrani-ui/src/welcome.rs`, `rust/girabrani-library/src/lib.rs`).

### 2026-12-20 - fb191ce in the original development repository

Home now features a recent song. Library offers shortcuts to artists, albums,
songs and favorites. Search opens a full collection from a section heading.
I also updated playback controls across the three styles
(`rust/girabrani-ui/src/look/home.rs`, `rust/girabrani-ui/src/player.rs`).

### 2026-12-20 - cc34719

I renamed the player Girabrani and moved the Rust workspace into its own
public repository. I gave the standalone Android and iOS builds their own
app identifier (`rust/Cargo.toml`, `rust/android/build.gradle.kts`, `rust/bench/ios.sh`).

I built a web player around the same demo album. Mastra prepares the audio
and waveforms. Friends vote while the host plays the music. I checked with
two local Convex clients that changing a vote updates the order, ties follow
the queue and advancing clears the votes for the next round
(`live/album.mjs`, `live/queue.ts`, `live/convex/rooms.ts`, `live/src/main.ts`).

### 2026-12-21 - b4c1f3d

I published the web player and the room functions together on Convex
(`live/convex/convex.config.ts`, `live/package.json`). I checked that all eight
audio files and covers matched the build. With two clients connected to the
production deployment, I verified that a guest vote changed the host’s queue
and advancing selected the winner and cleared the votes.
