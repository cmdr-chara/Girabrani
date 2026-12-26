"""Build the offline desktop installer for the host OS and architecture."""
import argparse
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]


def run(*args):
    subprocess.run(args, cwd=root, check=True)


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
            CFBundleVersion=version,
            CFBundleShortVersionString=version,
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


def manifest(version, files, target, key):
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
    output.write_text(json.dumps(release, indent=2) + "\n")
    print(output)
    if key is None:
        print("warning: unsigned manifest; the app installs only manifests signed with --sign")
        return
    # The secret key stays offline and is never copied into the repository.
    run("minisign", "-S", "-s", key.expanduser(), "-m", output, "-t", f"Girabrani {tag}")
    public = os.environ.get("GIRABRANI_UPDATE_PUBKEY")
    if public:
        run("minisign", "-V", "-P", public, "-m", output)
    print(f"{output}.minisig")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", nargs="+", type=Path, metavar="SETUP",
                        help="Generate the update manifest from the final desktop setup files")
    parser.add_argument("--sign", type=Path, metavar="KEY",
                        help="Sign the update manifest with this offline minisign secret key")
    args = parser.parse_args()
    system = {"Darwin": "macos", "Windows": "windows", "Linux": "linux"}[platform.system()]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=root))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "girabrani-ui")
    target = Path(metadata["target_directory"])
    if args.manifest:
        return manifest(version, args.manifest, target, args.sign)
    if not os.environ.get("GIRABRANI_UPDATE_PUBKEY"):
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
