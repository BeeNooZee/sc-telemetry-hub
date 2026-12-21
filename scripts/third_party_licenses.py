"""Collects the license texts of every Rust dependency (stdout), for the release archives."""
import json, pathlib, subprocess, sys

sys.stdout.reconfigure(encoding="utf-8")
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if p["source"] is None:
        continue
    print(f"\n{'=' * 70}\n{p['name']} {p['version']} - {p['license'] or 'see below'}\n{p['repository'] or ''}")
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
            print(f"\n--- {f.name}\n{f.read_text(encoding='utf-8', errors='replace')}")
