#!/usr/bin/env python3
"""Writes crates/astra-app/licenses/open-source.txt: every open-source component
that ships inside ASTRA (Windows and Linux builds) with its licence, as those
licences ask. Settings > About shows it, and the installer carries it. Also writes the
installer's licence page (crates/astra-app/bundle/LICENSE.txt) from LICENSE.

Run from the repository root after changing dependencies (a test fails when the
list no longer matches Cargo.lock or package.json):

    python3 tools/release/licenses.py

Needs `cargo` (with the crates downloaded, e.g. after a build or `cargo fetch`)
and `node_modules` (npm ci).
"""

import json
import os
import re
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(ROOT, "crates", "astra-app", "licenses", "open-source.txt")
# The licence page of the Windows installer: LICENSE in UTF-16 with a BOM (NSIS).
INSTALLER_LICENSE = os.path.join(ROOT, "crates", "astra-app", "bundle", "LICENSE.txt")
TARGETS = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]
SHIPPED_ROOTS = {"astra-app", "astra-hook"}

# Preferred licence when a component offers a choice ("MIT OR Apache-2.0").
PREFERENCE = [
    "MIT", "MIT-0", "Apache-2.0", "Zlib", "ISC", "BSD-2-Clause", "BSD-3-Clause",
    "0BSD", "Unlicense", "CC0-1.0", "BSL-1.0", "Unicode-3.0", "MPL-2.0",
]

MIT_TEXT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

# Code that is not a dependency but whose licence still applies.
EXTRA = [
    {
        "name": "Coucou",
        "version": "",
        "url": "https://github.com/Louis-CFM/coucou",
        "license": "MIT",
        "copyright": ["Copyright (c) 2026 Louis Raillé"],
    },
]

# Inside the Windows installer (not the app itself).
INSTALLER = [
    ("NSIS (Nullsoft Scriptable Install System)", "https://nsis.sourceforge.io", "zlib/libpng licence"),
    ("nsis_tauri_utils", "https://github.com/tauri-apps/nsis-tauri-utils", "MIT OR Apache-2.0"),
    ("Microsoft Edge WebView2 Runtime bootstrapper", "https://developer.microsoft.com/microsoft-edge/webview2/", "Microsoft software licence terms (redistributable)"),
]


def metadata(target=None):
    args = ["cargo", "metadata", "--format-version", "1", "--locked"]
    if target:
        args += ["--filter-platform", target]
    out = subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def shipped_ids(meta):
    packages = {p["id"]: p for p in meta["packages"]}
    members = set(meta["workspace_members"])
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [i for i in members if packages[i]["name"] in SHIPPED_ROOTS]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for dep in nodes[i]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    return {i for i in seen if i not in members}


def options(expr):
    """For each AND-part of the licence expression, the OR-choices, best first."""
    expr = (expr or "").replace("/", " OR ")
    expr = re.sub(r"\s+WITH\s+[\w.-]+", "", expr)
    expr = expr.replace("(", " ").replace(")", " ")
    parts = []
    for part in [a.strip() for a in re.split(r"\s+AND\s+", expr) if a.strip()]:
        opts = [o.strip() for o in re.split(r"\s+OR\s+", part) if o.strip()]
        opts.sort(key=lambda o: PREFERENCE.index(o) if o in PREFERENCE else 99)
        parts.append(opts)
    return parts or [["UNKNOWN"]]


def choose(expr, files):
    """The licences that apply: per AND-part, the best choice the component
    ships a text for (else the best choice)."""
    chosen = []
    for opts in options(expr):
        pick = next((o for o in opts if file_for(files, o, strict=True)), None)
        if pick is None:
            # A single unnamed licence file: pick the choice it actually holds.
            texts = " ".join(read(f) for f in files if not re.search(r"(?i)notice", os.path.basename(f)))
            marks = {"MIT": "Permission is hereby granted", "Apache-2.0": "Apache License", "CC0-1.0": "CC0 1.0",
                     "Zlib": "This notice may not be removed", "ISC": "Permission to use, copy, modify, and/or distribute"}
            pick = next((o for o in opts if marks.get(o) and marks[o] in texts), opts[0])
        if pick not in chosen:
            chosen.append(pick)
    return chosen


def licence_files(directory):
    try:
        names = sorted(os.listdir(directory))
    except OSError:
        return []
    return [os.path.join(directory, n) for n in names
            if re.match(r"(?i)^(licen[cs]e|copying|unlicense|notice)", n) and os.path.isfile(os.path.join(directory, n))]


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read().replace("\r\n", "\n").strip()


COPYRIGHT = re.compile(r"(?i)^(copyright\s*(\(c\)|©|\d{4})|\(c\)\s*\d{4}|©\s*\d{4}|copyright\s+[A-Z][\w.-]+)")


def copyright_lines(texts, authors, name):
    lines = []
    for text in texts:
        for line in text.splitlines():
            s = line.strip()
            if COPYRIGHT.match(s) and not re.search(r"(?i)copyright (notice|license|owner|holder|statement)|\[yyyy\]|\{yyyy\}|<year>", s):
                if s not in lines:
                    lines.append(s)
    if not lines:
        who = ", ".join(a.split("<")[0].strip() for a in authors if a.strip()) or f"the {name} authors"
        lines.append(f"Copyright (c) {who}")
    return lines


def file_for(files, lic, strict=False):
    """The component's own text for one licence, if it has one (strict: only a
    file named for that licence)."""
    keys = {
        "MIT": ["mit"], "MIT-0": ["mit"], "Apache-2.0": ["apache"], "Zlib": ["zlib"], "ISC": ["isc"],
        "BSD-2-Clause": ["bsd"], "BSD-3-Clause": ["bsd"], "0BSD": ["bsd"], "Unlicense": ["unlicense"],
        "CC0-1.0": ["cc0"], "BSL-1.0": ["bsl", "boost"], "Unicode-3.0": ["unicode"], "MPL-2.0": ["mpl"],
    }.get(lic, [])
    plain = [f for f in files if not re.search(r"(?i)notice", os.path.basename(f))]
    for f in plain:
        if any(k in os.path.basename(f).lower() for k in keys):
            return f
    if not strict and len(plain) == 1:
        return plain[0]
    return None


def components():
    full = metadata()
    by_id = {p["id"]: p for p in full["packages"]}
    members = set(full["workspace_members"])
    shipped = set()
    for target in TARGETS:
        shipped |= shipped_ids(metadata(target))
    others = {i for i in by_id if i not in members and i not in shipped}
    comps = []
    for i in sorted(shipped, key=lambda i: (by_id[i]["name"].lower(), by_id[i]["version"])):
        p = by_id[i]
        files = licence_files(os.path.dirname(p["manifest_path"]))
        comps.append({
            "name": p["name"], "version": p["version"],
            "url": p.get("repository") or p.get("homepage") or f"https://crates.io/crates/{p['name']}",
            "expr": p.get("license") or "", "files": files, "authors": p.get("authors") or [],
        })
    with open(os.path.join(ROOT, "package.json"), encoding="utf-8") as f:
        npm = json.load(f).get("dependencies", {})
    for name in sorted(npm):
        d = os.path.join(ROOT, "node_modules", *name.split("/"))
        with open(os.path.join(d, "package.json"), encoding="utf-8") as f:
            pj = json.load(f)
        author = pj.get("author")
        if isinstance(author, dict):
            author = author.get("name")
        repo = pj.get("repository")
        if isinstance(repo, dict):
            repo = repo.get("url")
        comps.append({
            "name": f"npm:{name}", "version": pj.get("version", ""),
            "url": (repo or f"https://www.npmjs.com/package/{name}").replace("git+", ""),
            "expr": pj.get("license") or "", "files": licence_files(d), "authors": [author] if author else [],
        })
    return comps, sorted({(by_id[i]["name"], by_id[i]["version"]) for i in others})


def main():
    comps, not_shipped = components()
    canon = {}  # licence -> canonical text found in some component
    groups = {}
    for c in comps:
        for lic in choose(c["expr"], c["files"]):
            own = file_for(c["files"], lic)
            # Copyright lines from the texts that are not another licence's template.
            mine = [f for f in c["files"] if f == own or not file_for([f], "Apache-2.0", strict=True)]
            entry = dict(c, copyright=copyright_lines([read(f) for f in mine], c["authors"], c["name"]))
            entry["text"] = read(own) if own else None
            notices = [read(f) for f in c["files"] if re.search(r"(?i)notice", os.path.basename(f))]
            entry["notice"] = "\n\n".join(notices) if lic == "Apache-2.0" else ""
            if entry["text"] and lic not in canon:
                canon[lic] = entry["text"]
            groups.setdefault(lic, []).append(entry)
    for e in EXTRA:
        groups.setdefault(e["license"], []).append(dict(e, text=None, notice="", files=[]))

    out = []
    w = out.append
    w("ASTRA — componentes de código abierto / open-source components")
    w("=" * 64)
    w("")
    w("ASTRA © 2026 JoseGR. Todos los derechos reservados / All rights reserved.")
    w("ASTRA está hecha con los componentes de código abierto de esta lista. Cada uno")
    w("conserva su licencia, que se reproduce aquí como esas licencias piden.")
    w("ASTRA is built with the open-source components listed below. Each keeps its")
    w("own licence, reproduced here as those licences require.")
    w("")
    total = sum(len(v) for v in groups.values())
    w(f"{total} componentes / components.")
    w("")
    w("Datos del tiempo / Weather data: Open-Meteo.com (CC BY 4.0), https://open-meteo.com/")
    w("")

    order = sorted(groups, key=lambda l: (PREFERENCE.index(l) if l in PREFERENCE else 99, l))
    for lic in order:
        entries = sorted(groups[lic], key=lambda e: e["name"].lower())
        w("")
        w("#" * 72)
        w(f"# {lic} ({len(entries)})")
        w("#" * 72)
        w("")
        if lic in ("MIT", "Apache-2.0"):
            for e in entries:
                w(f"- {e['name']} {e['version']}".rstrip() + f" — {e['url']}")
                for line in e["copyright"]:
                    w(f"    {line}")
                if e.get("notice"):
                    w("    NOTICE:")
                    for line in e["notice"].splitlines():
                        w(f"      {line}".rstrip())
            w("")
            if lic == "MIT":
                w("MIT License")
                w("")
                w("Copyright (c) <the holders listed above>")
                w("")
                w(MIT_TEXT)
            else:
                w(canon.get(lic, "Apache License, Version 2.0 — https://www.apache.org/licenses/LICENSE-2.0"))
            continue
        if lic == "MPL-2.0":
            w("Source code of these components (unchanged) / código fuente (sin cambios):")
            for e in entries:
                w(f"- {e['name']} {e['version']} — {e['url']} (https://crates.io/crates/{e['name']}/{e['version']})")
            w("")
            w(canon.get(lic, "Mozilla Public License 2.0 — https://mozilla.org/MPL/2.0/"))
            continue
        # Other licences: each component's own text (identical texts once).
        by_text = {}
        for e in entries:
            text = e["text"] or canon.get(lic)
            if not e["text"]:
                text = "\n".join(e["copyright"]) + "\n\n" + (canon.get(lic) or f"{lic} — https://spdx.org/licenses/{lic}.html")
            by_text.setdefault(text, []).append(e)
        for text, es in by_text.items():
            for e in es:
                w(f"- {e['name']} {e['version']}".rstrip() + f" — {e['url']}")
            w("")
            w(text)
            w("")
            w("-" * 72)

    w("")
    w("#" * 72)
    w("# Instalador de Windows / Windows installer")
    w("#" * 72)
    w("")
    for name, url, lic in INSTALLER:
        w(f"- {name} — {url} — {lic}")
    w("")
    w("#" * 72)
    w("# Solo para compilar o en otras plataformas (no van dentro de ASTRA)")
    w("# Build-time or other platforms only (not shipped inside ASTRA)")
    w("#" * 72)
    w("")
    for name, version in not_shipped:
        w(f"~ {name} {version}")
    w("")
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out))
    print(f"{OUT}: {total} components, {len(not_shipped)} not shipped")
    with open(os.path.join(ROOT, "LICENSE"), encoding="utf-8") as f:
        licence = f.read().replace("\r\n", "\n")
    with open(INSTALLER_LICENSE, "wb") as f:
        f.write(b"\xff\xfe" + licence.replace("\n", "\r\n").encode("utf-16-le"))
    print(f"{INSTALLER_LICENSE}: LICENSE for the installer")


if __name__ == "__main__":
    sys.exit(main())
