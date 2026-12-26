# Shared listening room

This hackathon demo plays an album in the host’s browser. Choose **Invite friends** to let guests vote on the next track.
Each browser gets one vote per track change and can change or withdraw it. Queue order breaks ties.
[Convex](https://www.convex.dev/) synchronizes votes and the queue for six hours.

The album uses [eight synthesized instrumentals](../rust/girabrani-audio/src/lib.rs) and [original verses](../rust/girabrani-library/src/lib.rs).
The artists and releases are fictional. The cover art and portraits are AI-generated.

## Run locally

Install Node.js 24, npm and FFmpeg alongside Rust. A [Mastra](https://mastra.ai/) workflow
runs the Rust audio generator and FFmpeg to prepare the web album.

From the repository root, run the following commands.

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
