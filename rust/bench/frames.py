"""Summarize Rune CSV or Android SurfaceFlinger display timestamps."""

import argparse
import csv
import math
import statistics
from pathlib import Path


def surfaceflinger(lines, *, ignore_idle=False):
    """Merge overlapping dumps of one layer's circular presentation history."""
    period = None
    tick = None
    seen = set()
    block = set()

    def merge():
        nonlocal period
        if seen and block and seen.isdisjoint(block):
            raise ValueError("SurfaceFlinger samples do not overlap. Poll the layer more often")
        # A phone can drop to 60 Hz at rest after the final presentation.
        if tick is not None and (not ignore_idle or block - seen):
            if period is not None and tick != period:
                raise ValueError("Expected a fixed positive display period")
            period = tick
        seen.update(block)
        block.clear()

    for line in lines:
        if not line.strip():
            continue
        fields = line.split()
        if len(fields) == 1:
            merge()
            tick = int(fields[0])
            if tick <= 0:
                raise ValueError("Expected a fixed positive display period")
        elif len(fields) == 3 and tick is not None:
            # The second field is actual presentation. Pending fences and
            # unused slots can become valid on the next poll.
            stamp = int(fields[1])
            if 0 < stamp < 2**63 - 1:
                block.add(stamp)
        else:
            raise ValueError("Unrecognized SurfaceFlinger latency record")
    merge()
    if not seen:
        raise ValueError("No presentations found. Check the SurfaceView layer name")
    return 1e9 / period, (("presented", i, str(t)) for i, t in enumerate(sorted(seen)))


def summarize(rows, hz, warmup, window=0):
    samples = [row[2] for row in rows if len(row) == 3 and row[0] == "presented"][warmup:]
    times = [int(value) for value in samples if value]
    if len(times) < 2:
        raise ValueError("Need at least two display timestamps after warmup")
    intervals = [(b - a) / 1e6 for a, b in zip(times, times[1:])]
    if min(intervals) <= 0:
        raise ValueError("Presentation timestamps must be strictly increasing")
    slowest = ""
    if window:
        if not 0 < window < len(times):
            raise ValueError("Need a full window of intervals after warmup")
        # Slide by a single presentation so a stall straddling a boundary
        # is reported at its full length. Use the same timestamps as the mean.
        first = max(range(len(times) - window), key=lambda i: times[i + window] - times[i])
        fps = 1e9 * window / (times[first + window] - times[first])
        at = (times[first] - times[0]) / 1e9
        slowest = f", worst {window} intervals {fps:.2f} FPS at +{at:.2f} s"
    missing = f", {samples.count('')} missing timestamps" if "" in samples else ""
    return interval_stats(intervals, hz) + missing + slowest


def interval_stats(intervals, hz):
    ordered = sorted(intervals)
    p95 = ordered[math.ceil(len(intervals) * 0.95) - 1]
    p99 = ordered[math.ceil(len(intervals) * 0.99) - 1]
    # At a fixed refresh rate, a gap closer to two ticks than one misses
    # at least one display opportunity. Allow for timestamp rounding.
    late = sum(ms * hz >= 1500 for ms in intervals)
    return (
        f"{1000 / statistics.mean(intervals):.2f} FPS, "
        f"median {statistics.median(intervals):.2f} ms, "
        f"p95 {p95:.2f} ms, p99 {p99:.2f} ms, max {max(intervals):.2f} ms, "
        f"{late}/{len(intervals)} long intervals at {hz:g} Hz"
    )


def swipes(file):
    """Split real swipes at their requested duration, excluding gaps between gestures."""
    hz = None
    drag, coast = [], []
    runs = file.read().split("start ")
    if runs[0].strip() or len(runs) < 2:
        raise ValueError("Expected swipe start markers")
    for run in runs[1:]:
        lines = run.splitlines()
        if len(lines) < 3 or not lines[0].split() or len(lines[1].split()) != 3:
            raise ValueError("Missing gesture duration or pre-gesture timestamp")
        duration = int(lines[0].split()[-1])
        previous = int(lines[1].split()[1])
        rate, rows = surfaceflinger(lines[2:], ignore_idle=True)
        if duration <= 0 or (hz is not None and hz != rate):
            raise ValueError("Expected positive durations and the same refresh rate for all gestures")
        hz = rate
        stamps = [int(value) for _, _, value in rows if int(value) >= previous]
        if len(stamps) < 3 or stamps[0] != previous:
            raise ValueError("Missing the start of a swipe. Poll the layer more often")
        boundary = stamps[1] + duration * 1_000_000
        for a, b in zip(stamps[1:], stamps[2:]):
            (drag if b <= boundary else coast).append((b - a) / 1e6)
    for label, intervals in [(f"{len(runs)-1} swipes", drag + coast), ("drag", drag), ("coast", coast)]:
        if intervals:
            yield f"{label}: {interval_stats(intervals, hz)}"


def timings(file, warmup):
    """Report each stage separately. Worker and GPU spans can overlap the UI."""
    data = csv.DictReader(file)
    if not data.fieldnames or "update_us" not in data.fieldnames:
        raise ValueError("Expected GIRABRANI_FRAME_TIMINGS CSV")
    rows = list(data)[warmup:]
    if not rows:
        raise ValueError("No frame reports after warmup")
    for column in data.fieldnames:
        if not column.endswith("_us") or column == "at_us":
            continue
        times = sorted(int(r[column]) / 1000 for r in rows if r[column])
        if times:
            p99 = times[math.ceil(0.99 * len(times)) - 1]
            yield (f"{column[:-3]} ({len(times)}/{len(rows)}) "
                   f"median {statistics.median(times):.2f} ms, "
                   f"p99 {p99:.2f} ms, max {times[-1]:.2f} ms")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--hz", type=float, default=60, help="fixed display refresh rate")
    source.add_argument("--surfaceflinger", action="store_true", help="read Android --latency dumps")
    source.add_argument("--swipes", action="store_true", help="compare drag and coast in marked Android dumps")
    source.add_argument("--timings", action="store_true", help="read GIRABRANI_FRAME_TIMINGS CSV")
    parser.add_argument("--warmup", type=int, help="initial events to skip (default 120, zero for swipes)")
    parser.add_argument("--window", type=int, default=0, help="report the slowest N consecutive presentation intervals")
    args = parser.parse_args()
    if args.warmup is None:
        args.warmup = 0 if args.swipes else 120
    if args.swipes and (args.window or args.warmup):
        parser.error("--swipes measures complete, separate gestures without warmup or rolling windows")
    if not math.isfinite(args.hz) or args.hz <= 0 or args.warmup < 0:
        parser.error("Use a positive refresh rate and a nonnegative warmup")
    if args.window < 0 or (args.timings and args.window):
        parser.error("--window takes a positive number of presentation intervals")
    for path in args.files:
        try:
            with path.open(newline="", encoding="utf-8-sig") as file:
                if args.swipes:
                    for summary in swipes(file):
                        print(path.name, summary)
                    continue
                if args.timings:
                    for summary in timings(file, args.warmup):
                        print(path.name, summary)
                    continue
                hz, rows = surfaceflinger(file) if args.surfaceflinger else (args.hz, csv.reader(file))
                print(path.name, summarize(rows, hz, args.warmup, args.window))
        except (OSError, ValueError) as error:
            parser.error(f"{path} — {error}")


if __name__ == "__main__":
    main()
