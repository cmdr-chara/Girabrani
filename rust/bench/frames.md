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
third moves the playhead in the expanded player. Each line reports how many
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

On Windows, keep the entire window unobscured. Rune defers redraws when
another window covers it. For an independent check, record the process with
PresentMon and divide 1000 by the mean positive `DisplayedTime` in milliseconds.
Count rows without a display duration separately.

## Android

Use a test build with the `capture` feature. In a separate test copy of
`ProbeActivity.onCreate`, add this before loading the native library.

```kotlin
if (intent.getBooleanExtra("bench_home", false)) {
    android.system.Os.setenv("GIRABRANI_MEASURE", "home", true)
    android.system.Os.setenv("GIRABRANI_TRACKS", "50000", true)
}
```

Use an isolated emulator. Verify its native size and refresh period, then
launch the test in a fresh process.

```sh
adb shell wm size
adb shell dumpsys SurfaceFlinger --latency
adb shell am force-stop dev.cmdrchara.girabrani
adb shell am start -n dev.cmdrchara.girabrani/.ProbeActivity --ez bench_home true
```

Android runs 2,400 scroll steps by default, about 20 seconds at 120 Hz.
`GIRABRANI_STEPS` overrides the step count for Home on either platform.
The `home` row reports track count, step count and elapsed nanoseconds
between draws 120 and the last step. Long Android runs skip the per-frame
log to avoid overflowing logcat.

Record the active SurfaceView's BLAST layer from
`adb shell dumpsys SurfaceFlinger --list`. Poll `--latency` for that layer often
enough to overlap successive samples. Deduplicate valid presentation timestamps
in the second column, then measure elapsed time across the remaining frames
after the first 120 frames. The first line is the refresh period of the display.
At 120 Hz the target is 8.33 ms. Report p95 and p99 alongside the average
frame rate, and count long intervals over 12.5 ms. Check that each block
overlaps the preceding one during the measurement. Repeat at least three
times with the same resolution, density and refresh rate.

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
