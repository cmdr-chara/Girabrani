"""Build the offline desktop installer for the host OS and architecture."""
import argparse
import base64
import hashlib
import json
import os
import platform
import plistlib
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]


def run(*args):
    subprocess.run(args, cwd=root, check=True)


def release_key(value):
    lines = value.strip().splitlines()
    public = lines[-1].strip() if lines else ""
    try:
        decoded = base64.b64decode(public, validate=True)
    except ValueError:
        decoded = b""
    if len(decoded) != 42 or not decoded.startswith(b"Ed"):
        raise SystemExit("Set GIRABRANI_UPDATE_PUBKEY to a Minisign Ed25519 public key "
                         "(generate with -G -E on Minisign 2)")
    return public


def check_google_client():
    client = os.environ.get("GIRABRANI_YOUTUBE_CLIENT_ID", "").strip()
    if not re.fullmatch(r"[A-Za-z0-9-]+\.apps\.googleusercontent\.com", client):
        raise SystemExit("Set GIRABRANI_YOUTUBE_CLIENT_ID to the Google Desktop client ID")
    if not os.environ.get("GIRABRANI_YOUTUBE_EMBED_CLIENT_SECRET", "").strip():
        raise SystemExit("Set GIRABRANI_YOUTUBE_EMBED_CLIENT_SECRET for the same Desktop client")


def mac_setup(binary, output, version):
    with tempfile.TemporaryDirectory() as folder:
        bundle = Path(folder) / "Girabrani-Setup.app"
        contents = bundle / "Contents"
        resources = contents / "Resources"
        resources.mkdir(parents=True)
        (contents / "MacOS").mkdir()
        shutil.copy2(binary, contents / "MacOS/Girabrani")
        (resources / "Girabrani.version").write_text(version)
        with (root / "girabrani-ui/Info.plist").open("rb") as handle:
            info = plistlib.load(handle)
        info.update(
            CFBundleExecutable="Girabrani",
            CFBundlePackageType="APPL",
            CFBundleIconFile="Girabrani",
            CFBundleVersion=version.partition("-")[0],
            CFBundleShortVersionString=version.partition("-")[0],
            NSHighResolutionCapable=True,
        )
        with (contents / "Info.plist").open("wb") as handle:
            plistlib.dump(info, handle)
        icons = Path(folder) / "Girabrani.iconset"
        icons.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                name = f"icon_{size}x{size}" + ("@2x" if scale == 2 else "") + ".png"
                pixels = str(size * scale)
                run("sips", "-z", pixels, pixels, "../docs/images/vinyl.png",
                    "--out", icons / name)
        run("iconutil", "-c", "icns", icons, "-o", resources / "Girabrani.icns")
        run("codesign", "--force", "--sign", "-", "--timestamp=none", bundle)
        run("codesign", "--verify", "--strict", bundle)
        run("ditto", "-c", "-k", "--keepParent", bundle, output)


def manifest(version, files, target, key, public):
    tag = f"v{version}"
    base = f"https://github.com/cmdr-chara/Girabrani/releases/download/{tag}"
    assets = []
    for path in files:
        if not path.name.startswith("Girabrani-Setup-"):
            raise SystemExit(f"Expected a desktop setup file, got {path}")
        digest = hashlib.sha256()
        with path.open("rb") as handle:
            for chunk in iter(lambda: handle.read(1024 * 1024), b""):
                digest.update(chunk)
        assets.append(dict(name=path.name, size=path.stat().st_size, state="uploaded",
                           browser_download_url=f"{base}/{path.name}",
                           digest="sha256:" + digest.hexdigest()))
    release = dict(tag_name=tag, draft=False, prerelease=False, assets=assets)
    output = target / "Girabrani-updates.json"
    signature = target / f"{output.name}.minisig"
    with tempfile.TemporaryDirectory(dir=target) as folder:
        staged = Path(folder) / output.name
        staged.write_text(json.dumps(release, indent=2) + "\n")
        if key:
            run("minisign", "-S", "-s", key.expanduser(), "-m", staged, "-t", f"Girabrani {tag}")
            if public:
                run("minisign", "-V", "-H", "-P", public, "-m", staged)
            (Path(folder) / signature.name).replace(signature)
        else:
            signature.unlink(missing_ok=True)
            print("warning: unsigned manifest; the app installs only manifests signed with --sign")
        staged.replace(output)
    print(output)
    if key:
        print(signature)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stable", action="store_true",
                        help="Require signed updates and Google sign-in for a release build")
    parser.add_argument("--manifest", nargs="+", type=Path, metavar="SETUP",
                        help="Generate the update manifest from the final desktop setup files")
    parser.add_argument("--sign", type=Path, metavar="KEY",
                        help="Sign the update manifest with this offline minisign secret key")
    args = parser.parse_args()
    if args.sign and not args.manifest:
        parser.error("--sign requires --manifest")
    if args.stable and args.manifest and not args.sign:
        parser.error("a stable manifest requires --sign")
    public = os.environ.get("GIRABRANI_UPDATE_PUBKEY")
    if args.stable and public is None:
        public = Path(__file__).with_name("girabrani-update.pub").read_text()
    if args.stable or (args.sign and public):
        public = release_key(public)
        os.environ["GIRABRANI_UPDATE_PUBKEY"] = public
    if args.stable and not args.manifest:
        check_google_client()
    system = {"Darwin": "macos", "Windows": "windows", "Linux": "linux"}[platform.system()]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=root))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "girabrani-ui")
    target = Path(metadata["target_directory"])
    if args.manifest:
        return manifest(version, args.manifest, target, args.sign, public)
    if not public:
        print("warning: GIRABRANI_UPDATE_PUBKEY is unset; this build never installs updates")
    run("cargo", "build", "--release", "--locked", "--bin", "girabrani-ui")
    host = subprocess.check_output(["rustc", "-vV"], cwd=root, text=True)
    arch = next(line.split()[1].split("-")[0] for line in host.splitlines() if line.startswith("host:"))
    binary = target / "release" / ("girabrani-ui.exe" if system == "windows" else "girabrani-ui")
    suffix = {"windows": ".exe", "macos": ".zip", "linux": ""}[system]
    output = target / f"Girabrani-Setup-{system}-{arch}{suffix}"
    if system == "macos":
        mac_setup(binary, output, version)
    else:
        shutil.copy2(binary, output)
    print(output)


if __name__ == "__main__":
    main()
