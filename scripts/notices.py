"""Collect license texts for the Windows Rust dependencies after a locked build."""
import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
args = ["cargo", "metadata", "--format-version", "1", "--locked", "--offline",
        "--filter-platform", "x86_64-pc-windows-msvc"]
packages = json.loads(subprocess.check_output(args, cwd=root))["packages"]
third_party = sorted((p for p in packages if p["source"]), key=lambda p: (p["name"], p["version"]))
apache = next(Path(p["manifest_path"]).parent / "license-apache-2.0"
              for p in third_party if p["name"] == "windows")
bodies = {}
lines = ["LumaView  |  Third-party Rust code  |  x86_64-pc-windows-msvc", "",
         "Source packages: https://crates.io/crates/<name>/<version>",
         "The package versions and checksums are pinned in Cargo.lock.",
         "The license text identifiers below refer to the numbered blocks that follow.", ""]
for p in third_party:
    folder = Path(p["manifest_path"]).parent
    files = sorted(item for item in folder.iterdir()
                   if item.is_file() and item.name.upper().startswith(
                       ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE")))
    if not files and p["name"] in ("zune-core", "zune-jpeg", "lofty", "lofty_attr", "ogg_pager") and "Apache-2.0" in p["license"]:
        # These crates declare Apache-2.0 as an option but omit the text.
        files = [apache]
    if not files:
        raise ValueError(f"No license file for {p['name']}")
    nums = []
    for file in files:
        content = file.read_text(encoding="utf-8-sig").strip()
        if content:
            nums.append(str(bodies.setdefault(content, 1 + len(bodies))))
    lines.append(f"{p['name']} {p['version']}   {p['license']}   [{', '.join(nums)}]")
for content, idx in bodies.items():
    lines += ["", "-" * 72, f"[{idx}]", content]
(root / "RUST-LICENSES.txt").write_text("\n".join(lines) + "\n", encoding="utf8")
print(f"{len(third_party)} crates, {len(bodies)} distinct license/notice texts")
