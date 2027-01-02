"""Stage only the Android Rune facade, keeping the locked dependency graph."""

import hashlib
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def check_policy(rune: Path, crate: Path, scratch: Path) -> None:
    """Run the patched state machine on the host without an emulator."""
    source = scratch / "check.rs"
    machine = rune.parent / "rune-core/src/machine.rs"
    policy = crate / "src/platform/android/perf_hint.rs"
    source.write_text(
        f'#[path={json.dumps(str(machine.resolve()))}] mod machine;\n'
        f'#[path={json.dumps(str(policy.resolve()))}] mod perf_hint;\n'
        + Path("bench/android_scroll.rs").read_text()
    )
    exe = scratch / "check"
    subprocess.run(["rustc", "--edition=2024", "-A", "dead_code", source, "-o", exe], check=True)
    subprocess.run([exe], check=True)


def stage(rune: Path, work: Path) -> Path:
    patch = Path("android/rune.patch").resolve()
    cargo = Path("Cargo.toml").read_text()
    pin = re.search(r'^rune = \{ (git = "[^"]+", rev = "[0-9a-f]{40}")', cargo, re.M)
    if not pin:
        raise ValueError("Expected a pinned Rune Git dependency")
    source = pin[1]
    digest = hashlib.sha256(source.encode() + patch.read_bytes() + Path(__file__).read_bytes())
    digest.update(Path("bench/android_scroll.rs").read_bytes())
    output = work / digest.hexdigest()[:20]
    if not output.is_dir():
        work.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=work) as directory:
            root = Path(directory) / "workspace"
            crate = root / "crates/rune"
            shutil.copytree(rune, crate)
            # Workspace dependencies use local paths upstream. Point them to
            # the very same Git source Cargo resolved for the unmodified crate.
            manifest = (rune.parents[1] / "Cargo.toml").read_text()
            (root / "Cargo.toml").write_text(re.sub(r'path = "crates/[^"]+"', source, manifest))
            package = crate / "Cargo.toml"
            package.write_text(package.read_text().replace(
                "[package]", '[package]\nworkspace = "../.."', 1
            ))
            with patch.open("rb") as changes:
                subprocess.run(["patch", "-s", "-f", "-p1", "-F0"], cwd=crate,
                               stdin=changes, check=True)
            check_policy(rune, crate, Path(directory))
            root.rename(output)
    return output / "crates/rune"


if __name__ == "__main__":
    print(stage(Path(sys.argv[1]), Path("target/android/rune")))
