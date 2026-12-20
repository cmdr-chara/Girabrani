"""Stage notices from the resolved dependencies and locate Rune's mobile hosts."""

import json
import shutil
import sys
from pathlib import Path

packages = json.load(sys.stdin)["packages"]
rune = next(Path(p["manifest_path"]).parent for p in packages if p["name"] == "rune")
root = rune.parents[1]
platform = sys.argv[1]
if platform not in {"android", "ios"}:
    raise SystemExit("Expected android or ios")
assets = Path("target") / platform / "assets/licenses"
if assets.exists():
    shutil.rmtree(assets)
assets.mkdir(parents=True)
shutil.copy("../LICENSE", assets / "Girabrani.txt")
shutil.copy(root / "LICENSE", assets / "Rune.txt")
shutil.copy(root / "THIRD_PARTY_NOTICES.md", assets)
shutil.copy(root / "crates/rune-a11y/THIRD_PARTY_NOTICES.md", assets / "Rune-a11y.md")
shutil.copy(rune / "assets/Inter-LICENSE.txt", assets)
shutil.copy("girabrani-ui/LiquidRune-LICENSE.txt", assets)

# Keep the Android app's upstream texts together, including the notices for
# AndroidX Media3, Kotlin and Guava shared with this smaller benchmark build.
if platform == "android":
    shutil.copytree("../licenses", assets / "Girabrani-Android")
else:
    shutil.copy("../licenses/paper-shaders-LICENSE.txt", assets)

with (assets / "dependencies.txt").open("w", encoding="utf-8") as notices:
    print("Liquid Rune contributors, MIT. Adapted glass shader and optics for Girabrani.", file=notices)
    print("https://github.com/theatlasteam/liquidrune/tree/95878114fd456a53d727f09cd45b8d2efcfcadc6", file=notices)
    print("Paper Shaders by Paper Design, Apache-2.0. Adapted to WGSL for Girabrani Liquid Metal.", file=notices)
    print("https://github.com/paper-design/shaders/tree/1923e9f536ea079e2a95d23291cbfacfd69d37f6", file=notices)
    for package in packages:
        if not package["source"]:
            continue
        name = package["name"]
        version = package["version"]
        print(name, version, package["license"], file=notices)
        folder = Path(package["manifest_path"]).parent
        for pattern in ["LICENSE*", "NOTICE*"]:
            for license_file in folder.glob(pattern):
                if license_file.is_file():
                    shutil.copy(license_file, assets / f"{name}-{version}-{license_file.name}")
print(rune)
