"""Exercise the Rune frontend and capture isolated, offscreen snapshots."""

import sys
from pathlib import Path

# Keep bench/queue.py from shadowing the standard library queue used by futures.
if sys.path and Path(sys.path[0]).resolve() == Path(__file__).resolve().parent:
    sys.path.pop(0)

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
from itertools import product
import os
import struct
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
SCENES = ("home", "settings", "appearance", "player", "lyrics")
PAGES = (
    "library", "empty", "search", "artists", "artist", "albums", "album", "songs",
    "favorites", "browse", "folders", "years", "credits", "composers", "group",
    "ratings", "marks", "stats", "duplicates", "lists", "list", "add", "delete",
    "new", "edit-list", "smart", "held-track", "held-list", "held-album",
    "track", "player-menu", "trackmarks", "tags", "bulk", "review", "artwork",
    "online", "queue", "queue-tools", "info", "file", "processing", "output", "eq", "auto",
    "profile", "visual", "services", "account-youtube", "account-apple", "account-tidal",
    "connected-youtube", "connected-apple", "connected-tidal",
    "youtube", "custom", "library-data", "backup",
    "about", "sound", "player-options", "library-options", "queue-options",
    "settings-search", "recent-playing", "lyrics-bilingual", "desktop-bilingual", "album-blue",
    "list-folders", "list-folder", "list-rows", "edit-folder", "queue-mixed", "player-turntable",
    "queue-find", "desktop-find", "mini-minimal", "player-preview", "player-preview-wave",
    "player-views", "mini-plain", "mini-songs", "mini-playlist",
)


def viewport(value):
    try:
        width, height = map(int, value.split("x"))
        if width > 0 and height > 0:
            return width, height
    except ValueError:
        pass
    raise argparse.ArgumentTypeError("Use WIDTHxHEIGHT, e.g. 960x800")


def capture(binary, folder, page, style, theme, scale, size=(430, 840)):
    scene = style
    if page in SCENES:
        scene = page if style == "liquid" else f"{page}-{style}"
    dimensions = f"{size[0]}x{size[1]}"
    suffix = "" if size == (430, 840) else f"-{dimensions}"
    name = f"{page}-{style}-{theme}-{scale}{suffix}.png"
    path = folder / name
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        dest = Path(temp) / name
        env = {**os.environ, "RUNE_PREFS_DIR": temp}
        for key in ("GIRABRANI_DOCK", "GIRABRANI_MEASURE", "GIRABRANI_PAGE"):
            env.pop(key, None)
        if page in PAGES:
            env["GIRABRANI_PAGE"] = page
        result = subprocess.run(
            [binary, "--scene", scene, "--theme", theme, "--size", dimensions,
             "--text-scale", str(scale), "--snap", dest],
            env=env, cwd=ROOT, capture_output=True, text=True, timeout=45,
        )
        if result.returncode or not dest.exists():
            raise RuntimeError(f"{name}: {result.stderr}")
        data = dest.read_bytes()
        if not data.startswith(b"\x89PNG\r\n\x1a\n") or not data.endswith(b"IEND\xaeB`\x82"):
            raise ValueError(f"Incomplete PNG: {name}")
        width, height = struct.unpack(">II", data[16:24])
        if not width or not height or width * size[1] != height * size[0]:
            raise ValueError(f"Unexpected snapshot dimensions: {name} {width}x{height}")
        dest.replace(path)
    return hashlib.sha256(data).digest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "target" / "screens")
    parser.add_argument("--size", type=viewport, action="append", metavar="WIDTHxHEIGHT",
                        help="Viewport in points, repeat for more sizes (default 430x840)")
    parser.add_argument("pages", nargs="*", help="Subset of pages, e.g. search track queue")
    args = parser.parse_args()
    pages = args.pages or SCENES + PAGES
    for page in pages:
        if page not in SCENES + PAGES:
            parser.error(f"Unknown page: {page}")
    subprocess.run(["cargo", "test", "--locked", "-p", "girabrani-ui", "--lib"],
                   cwd=ROOT, check=True)
    subprocess.run(["cargo", "build", "--locked", "-p", "girabrani-ui",
                    "--bin", "girabrani-ui", "--features", "capture"], cwd=ROOT, check=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    binary = ROOT / target / "debug" / ("girabrani-ui.exe" if os.name == "nt" else "girabrani-ui")
    check_screens(binary, args.out.resolve(), pages, args.size or [(430, 840)])


def check_screens(binary, folder, pages, sizes):
    folder.mkdir(parents=True, exist_ok=True)
    variants = list(product(("liquid", "material", "miuix"), ("light", "dark"),
                            (1, 2), dict.fromkeys(sizes)))
    seen = {}
    with ThreadPoolExecutor(max_workers=3) as workers:
        for page in pages:
            # The sidebar is only mounted in Columns::Expanded. At narrower
            # widths the album underneath would duplicate the album snapshot.
            jobs = {case: workers.submit(capture, binary, folder, page, *case)
                    for case in variants if page != "desktop-find"
                    or (case[3][0] >= 1080 * case[2] and case[3][1] >= 448)}
            for (style, theme, scale, size), job in jobs.items():
                # Immersive lyrics and full-bleed Liquid albums can inherit the
                # sleeve's brightness in both system appearances.
                immersive = page in ("player", "lyrics", "lyrics-bilingual") or (
                    style == "liquid" and page in ("album", "album-blue", "desktop-bilingual")
                )
                # Expanded queue views share the artwork-lit player in wide
                # layouts. Keep checking both phone and sidebar appearances.
                if page in ("queue-find", "queue-mixed"):
                    width, height = size
                    immersive = width >= 720 or (width >= 520 and width > 1.3 * height)
                key = (theme if immersive else None, job.result())
                case = (page, style, theme, scale, size)
                if key in seen:
                    raise ValueError(f"Identical captures: {case} and {seen[key]}")
                seen[key] = case
            print(f"{page}: {len(jobs)} snapshots", flush=True)
    print(f"{len(seen)} snapshots checked in {folder}")


if __name__ == "__main__":
    main()
