#!/usr/bin/env python3
"""Writes latest.json, the manifest ASTRA's updater reads (Tauri updater v2).

usage: manifest.py VERSION BASE_URL OUT [--windows SETUP.exe] [--linux APP.AppImage]

Each package must have its minisign signature beside it (`<file>.sig`, made by
`tauri build` with createUpdaterArtifacts). BASE_URL is where the files will
be downloaded from (the release's download address). Only the AppImage is
offered on Linux: a .deb/.rpm install updates through its own package.
"""
import argparse
import datetime
import json
import os
import sys
import urllib.parse


def entry(path, base):
    with open(path + ".sig", encoding="utf-8") as f:
        signature = f.read().strip()
    name = os.path.basename(path)
    return {"url": base.rstrip("/") + "/" + urllib.parse.quote(name), "signature": signature}


def manifest(version, base, windows=None, linux=None, now=None):
    platforms = {}
    if windows:
        e = entry(windows, base)
        platforms["windows-x86_64-nsis"] = e
        platforms["windows-x86_64"] = e
    if linux:
        platforms["linux-x86_64-appimage"] = entry(linux, base)
    if not platforms:
        raise SystemExit("no packages given")
    now = now or datetime.datetime.now(datetime.timezone.utc)
    return {
        "version": version.lstrip("v"),
        "notes": f"ASTRA {version.lstrip('v')}",
        "pub_date": now.replace(microsecond=0).isoformat().replace("+00:00", "Z"),
        "platforms": platforms,
    }


def main(argv):
    p = argparse.ArgumentParser()
    p.add_argument("version")
    p.add_argument("base_url")
    p.add_argument("out")
    p.add_argument("--windows")
    p.add_argument("--linux")
    a = p.parse_args(argv)
    m = manifest(a.version, a.base_url, a.windows, a.linux)
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(m, f, indent=2)
        f.write("\n")
    print(f"{a.out}: {', '.join(m['platforms'])}")


if __name__ == "__main__":
    main(sys.argv[1:])
