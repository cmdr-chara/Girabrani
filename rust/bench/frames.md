# Measuring 120 Hz

Run these commands from `rust/` with the same window size and display settings
for both builds. The default library contains 50,000 synthetic tracks. Set
`GIRABRANI_TRACKS` to change its size.

## UI thread

```sh
cargo run --locked --release -p girabrani-ui --features capture -- --bench-120
```

Each scenario warms up for 120 frames, then measures 360 updates at a simulated
120 Hz. The first two scroll Home and Search with the desktop queue open. The
third moves the playhead in the expanded player. The remaining scenarios scroll
the library results for “Luce” in the queue and Home with the minimal mini
player, first on desktop and then at 393 × 852. The final phone run scrolls
Player settings with the live preview and minimal controls visible.
Each line reports how many
updates exceeded 8.33 ms, plus the median, 95th percentile and maximum duration.
These times cover input, view construction, layout and scene updates. The GPU
and compositor still need time to present the frame.

## Large libraries

Use the phone viewport (430 × 932) to compare typing, scrolling, opening and
closing the player, and steady playback. Run the library benchmark separately
to isolate the time spent on exact and fuzzy search and duplicate detection.

```sh
cargo run --locked --release -p girabrani-ui --features capture -- --bench-library
cargo test --locked --release -p girabrani-library --test search -- --ignored --nocapture
```

The second command uses a fixed fixture of 50,000 tracks. The first fuzzy
query includes index construction. Subsequent queries reuse that index.
The duplicate scan takes 10,000 tracks in a reproducible mixed order.

## Native window

In PowerShell, run the capture build from the previous step.

```powershell
$env:GIRABRANI_MEASURE = "home"
try {
    .\target\release\girabrani-ui.exe > home.csv
} finally {
    Remove-Item Env:GIRABRANI_MEASURE
}
```

The desktop window scrolls Home for 600 steps and exits. Leave it visible and avoid
interacting with it. Discard the first 120 samples for warmup. Rows beginning
with `drawn` contain a timestamp in nanoseconds and the scroll offset. Rows
beginning with `presented` contain a sequence number and the display timestamp
in nanoseconds when available. Missing timestamps can mean discarded frames
or unavailable platform data. Report them separately. Only display timestamps
can establish the observed presentation rate.

On Linux, use the same release build on a visible desktop. Set `--hz` to
the monitor's fixed refresh rate. Keep window size, display scale and power
profile identical between runs and let other builds finish first.

```sh
GIRABRANI_MEASURE=home target/release/girabrani-ui > home.csv
GIRABRANI_MEASURE=seek target/release/girabrani-ui > seek.csv
python3 bench/frames.py --hz 60 home.csv seek.csv
```

The second run sweeps the seek bar back and forth in the expanded player
without playing audio. The last column of each `drawn` row then contains
the preview position in milliseconds. Use `RUNE_WHOLE_FRAMES=1` to compare
against full redraws on Linux.

The report skips the first 120 presentation events. It counts intervals
of at least 1.5 refresh periods as long and lists missing timestamps
separately. This threshold assumes a fixed refresh rate.

On Windows, keep the entire window unobscured. Rune defers redraws when
another window covers it. For an independent check, record the process with
PresentMon and divide 1000 by the mean positive `DisplayedTime` in milliseconds.
Count rows without a display duration separately.

## Android

In an isolated test copy, add `--features capture` to the `cargo build`
command in `bench/android.sh`. In `ProbeActivity.onCreate`, add this
before loading the native library. Keep these intent extras out of releases.

```kotlin
val scenario = intent.getStringExtra("scenario")
val scenes = setOf("home", "mini-minimal", "mini-minimal-live",
    "library", "songs", "albums", "playlists", "playlist",
    "queue", "queue-mixed", "queue-find", "queue-editor", "lyrics", "settings", "appearance", "seek")
if (scenario != null && scenario in scenes) {
    android.system.Os.setenv("RUNE_GPU_LOG", "1", true)
    android.system.Os.setenv("GIRABRANI_MEASURE", scenario, true)
    android.system.Os.setenv("GIRABRANI_TRACKS", "50000", true)
    val steps = intent.getIntExtra("steps", 2400).coerceIn(120, 36000)
    android.system.Os.setenv("GIRABRANI_STEPS", steps.toString(), true)
    if (intent.getBooleanExtra("profile", false)) {
        android.system.Os.setenv("GIRABRANI_FRAME_TIMINGS", cacheDir.resolve("timings.csv").absolutePath, true)
    }
    if (intent.getBooleanExtra("still", false)) {
        android.system.Os.setenv("GIRABRANI_FROZEN", "1", true)
    }
    if (intent.getBooleanExtra("cpu", false)) {
        android.system.Os.setenv("RUNE_CPU_FIRST", "only", true)
    }
}
```

Use an isolated emulator. Select the virtual device with `ANDROID_SERIAL`.
Start the emulator with `-gpu swiftshader` for software Vulkan and GLES.
The `cpu` extra selects Rune's own CPU rasterizer instead. Check logcat for
`android CPU fallback degraded GPU-only feature` and compare the images.
A fast run that loses effects cannot establish equivalent visual quality.
The Android activity's `hardwareAccelerated` flag controls a separate drawing
path. To test that flag too, set it only on the test copy of `ProbeActivity`.

```sh
adb shell wm size
adb shell dumpsys SurfaceFlinger --latency
adb shell am force-stop dev.cmdrchara.girabrani
adb shell am start -n dev.cmdrchara.girabrani/.ProbeActivity --es scenario home --ez cpu true
```

Android runs 2,400 scroll steps by default, about 20 seconds at 120 Hz.
`GIRABRANI_STEPS` overrides the step count for any of the scenes above.
The same scene names work with `GIRABRANI_MEASURE` on desktop when the
requested scroll view is present. Use a portrait phone for the mobile routes.

| Scene | Workload |
|---|---|
| `home`, `library` | Scroll the landing page with artwork and mini player |
| `mini-minimal` | Scroll Home with the minimal player and request a full view rebuild at each step |
| `mini-minimal-live` | Scroll the same Home by changing only the viewport offset |
| `mini-detached` | Same scroll with a separate Search button. Freeze the last frame to test pressing Search and dragging past the last tab |
| `songs`, `albums` | Scroll all songs or the album grid in Library |
| `playlists` | Scroll the index of 16 manual and four smart playlists |
| `playlist` | Scroll a manual playlist containing the entire catalog, starting at its artwork |
| `queue` | Scroll the full playback order inside the expanded player |
| `queue-mixed` | Scroll the same order with every fifth track marked as manually added, including the section boundaries |
| `queue-find` | Scroll library matches in the expanded player's queue |
| `desktop-find` | Scroll the same results in the desktop side panel at 1280 × 820 or wider |
| `queue-editor` | Scroll the full queue management page |
| `lyrics` | Manually scroll 90 synthetic timed cues with playback paused |
| `settings`, `appearance` | Scroll the preferences index or the Appearance pane |
| `seek` | Sweep the seek bar in the expanded player |

Scroll scenes move up to 360 logical pixels over 60 steps and back over
the next 60. Short pages use their actual scroll range. A row starting
with the scene name reports track count, step count and elapsed nanoseconds
between draws 120 and the last step. Long Android runs skip the per-frame
log to avoid overflowing logcat.

Compare each build with its predecessor **within the same scene**. The two
minimal player scenes use the same positions, assets, resolution and glass.
The live variant lets Rune keep the existing view until a real state change
requires a rebuild. It does not simulate touch delivery, a fling or a folding
dock. Keep the original `mini-minimal` run for comparison with older results.
With profiling enabled, check the cumulative `rebuilds` and `remounts` in
the application log. They include setup and warmup. Use the SurfaceFlinger
timestamps for FPS and repeat in reverse order to check for load changes.

Read the current SurfaceView's BLAST layer name from
`adb shell dumpsys SurfaceFlinger --list`. On Android 15, keep the name
through its numeric `#` suffix without the enclosing `RequestedLayerState`
or parent ID. Collect repeated dumps of the same layer into a fresh file
while the benchmark runs. For example, with the layer name in `LAYER`,

```sh
for n in $(seq 1 36); do
    adb shell "dumpsys SurfaceFlinger --latency '$LAYER'"
    sleep 0.5
done > home-latency.txt
python3 bench/frames.py --surfaceflinger home-latency.txt
```

The script checks for overlapping samples, deduplicates actual presentation
times and reads the refresh period from the dumps. Repeat at least three
times for each scenario at the same resolution, density and refresh rate.
Use `--es scenario seek` for the turntable. Report device and emulator
results separately.

### Physical phone swipes

Use the same SurfaceView, display mode, page, library and gestures for both
builds. In an Android shell, append a marker and the last completed presentation
before each swipe, then sample the layer until the movement stops. This example
uses a portrait 1220 × 2712 display. Adjust the coordinates to the device.

```sh
echo "start up 1080"
dumpsys SurfaceFlinger --latency "$LAYER" | awk 'NF == 3 && $2 > 0 && $2 < 9e18 {last=$0} END {print last}'
input swipe 589 1890 589 680 1080 &
action=$!
for poll in $(seq 1 9); do
    sleep 0.39
    dumpsys SurfaceFlinger --latency "$LAYER"
done
wait "$action"
```

Save stdout and run `python3 bench/frames.py --swipes before.txt after.txt`.
The last number on the marker is the gesture duration in milliseconds.
The first new presentation starts the clock. Drag and coast are estimates
based on the requested duration, so use a system trace for precise input timing.
The report includes slow frames from the start, excludes pauses between swipes
and ignores refresh changes in polls with no new presentations. It rejects
missing history or refresh changes during motion.

### High refresh with hardware acceleration

Use the host GPU on the emulator and omit the `cpu` extra. Verify the selected
adapter and the actual display period. A 120 Hz display reports about
8,333,333 ns. Alternate the two builds and repeat each scene for 720 steps,
then run each for 2,400 steps. Compare the long intervals and p95 alongside
the median of the short runs' FPS.

```sh
adb shell am force-stop dev.cmdrchara.girabrani
adb shell am start -n dev.cmdrchara.girabrani/.ProbeActivity --es scenario seek --ei steps 720
```

For visual regression checks, add `--ez still true` to hold the final pose
instead of exiting. This mode skips timing output. Use `--ei steps 146`
for a mid-scroll comparison or `--ei steps 162` for seek, wait for the full-size artwork to
settle, then save a native screenshot with `adb exec-out screencap -p`.
Force-stop the test activity before launching another scenario.
Check the label, needle, illuminated groove and glass over the scrolling
shelves. Open and dismiss the player by tap and by drag, then verify the
original scroll position and a track change while the player covers Home.
Also check a larger display where the backdrop exceeds the layer budget.

### Open playlist

Use `--es scenario playlist` for the open page with 50,000 tracks. The
`playlists` scenario exercises the index instead. Alternate the order of
the builds across three pairs of 2,400 steps. Check that the selected GPU,
refresh period and track count stay constant. Record host load for each
emulator run. Keep the final 4,800-step run separate from the paired results.

On a 1080 × 2400 phone at 420 dpi, compare frozen frames at steps 120,
129, 146, 160, 169 and 180. They span the full banner, fractional scroll
positions and the compact header. Exclude only the Android clock strip.
Check the glass buttons over both artwork and text. A configured video
must keep drawing while the cover scrolls. Drag back and forth across
the header threshold and check that the dock stays at its full height.

### Sustained scrolling

For sustained comparisons use three pairs of 4,800 steps in alternating
order. Repeat 14,400 steps twice (two minutes each at 120 Hz), then use
36,000 steps for a five-minute check of the final build. Read the same
SurfaceView throughout each run and start a fresh log after every launch.
At 120 Hz the 127-entry buffer covers just over a second. Poll every 0.4 s
until the final frame. The slowest rolling window of 120 intervals locates
a brief slowdown even when the average stays close to the refresh rate.

```sh
python3 bench/frames.py --surfaceflinger --window 120 playlist-display.txt
python3 -m unittest bench.test_frames
```

In a separate diagnostic run, pass `--ez profile true` to the test activity.
This opts into Rune frame observations in the capture build. Use a debuggable
test APK and collect the file after the activity finishes. For desktop
captures, set `GIRABRANI_FRAME_TIMINGS` to a writable file path instead.

```sh
adb exec-out run-as dev.cmdrchara.girabrani cat cache/timings.csv > playlist-timings.csv
python3 bench/frames.py --timings playlist-timings.csv
```

The CSV uses Rune sequence numbers and microseconds since startup for
`at_us`. The stage columns contain durations in microseconds. The UI can
wait on a swapchain image or a previous worker job. Worker submission,
the present call and GPU execution can overlap, so read each independently.
Blank values mean the measurement was unavailable or still in flight.
Use SurfaceFlinger for display FPS. On an emulator, also sample host CPU
pressure, emulator thread scheduling delays and GPU busy time at matching
intervals. Compare runs with similar host contention. Keep all other
compilation and profiling separate from the main comparison.

## Reopening a saved desktop library

Use the capture executable with `GIRABRANI_MEASURE` unset. Set
`RUNE_PREFS_DIR` to an isolated directory containing
`dev.cmdrchara.girabrani/last-library.json` and set
`GIRABRANI_MEASURE_RESTORE=1`. Run the app without arguments.
The normal boot path reads the saved catalog. The app writes `first` for the
first frame and `ready` for the first frame with the restored library, then
exits. Each row gives nanoseconds since UI startup and the track count.
Check the count before using a sample. Both timestamps can be identical
when the catalog is ready before the first frame. Background checks of the
audio files may still be running.

## Adaptive layout

Capture the same paused song, library and playlist shortcuts at phone, tablet
and desktop widths. The filenames include the viewport for non-default sizes.
Repeat `--size` to check all three styles, both appearances and two text scales
at each size with one test run and one build.

```sh
python3 bench/screens.py --size 430x840 --size 960x800 --size 1360x820 recent-playing search library
```

Check the playlist grid, list, open folder and queue using the same sample library.
On the phone, confirm the first queued track fits with large text. At desktop
width, check that the sidebar expands the same folder as the main panel.

```sh
python3 bench/screens.py --size 320x640 --size 393x852 --size 1360x820 list-folders list-rows list-folder edit-folder queue-mixed queue-find desktop-find player-turntable
```

To compare the account forms and playlist dialogs, capture the same routes at
both widths. The account scenes open the form without starting authorization.
The YouTube scene reflects whether Google sign-in is configured.

```sh
python3 bench/screens.py --size 320x700 --size 1440x900 services account-youtube account-apple account-tidal add delete
```

The navigation rail appears at 840 × 500 usable points. Starting at 1080
points wide, the sidebar can expand and the queue can appear alongside it.
Below 448 points of usable height, wide windows keep the compact rail.
Larger text raises the width thresholds. Use different `--out` folders to
compare revisions.

In a Sixel terminal such as Foot, ImageMagick can show the phone and desktop
captures together without opening a browser.

```sh
magick target/screens/recent-playing-liquid-dark-1.png \
  target/screens/recent-playing-liquid-dark-1-1360x820.png -resize x480 +append sixel:-
```
