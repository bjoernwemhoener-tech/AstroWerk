"""Collect the license texts shipped with Rust dependencies for one target."""
import json
from pathlib import Path
import subprocess
import sys

target = sys.argv[1]
metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1",
    "--filter-platform", target
]))
texts = {}
lines = ["AstroWerk third-party notices", "https://github.com/bjoernwemhoener-tech/AstroWerk", ""]
for pkg in sorted(metadata["packages"], key=lambda p: p["name"]):
    if not pkg["source"]:
        continue
    name = pkg["name"] + " " + pkg["version"]
    lines.append(f'{name} | {pkg["license"] or "see license file"} | https://crates.io/crates/{pkg["name"]}/{pkg["version"]}')
    root = Path(pkg["manifest_path"]).parent
    for path in sorted(root.iterdir()):
        if path.is_file() and path.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")):
            content = path.read_text(encoding="utf-8", errors="replace").strip()
            texts.setdefault(content, []).append(name)
for content, names in texts.items():
    lines.extend(["", "----------------------", ", ".join(names), "", content])
Path("dist").mkdir(exist_ok=True)
Path("dist/THIRD-PARTY.txt").write_text("\n".join(lines), encoding="utf-8")
