"""Writes the licences of everything built into the game to the file named on the command line."""
import json
import pathlib
import subprocess
import sys

target = sys.argv[2:]  # e.g. x86_64-pc-windows-msvc
command = ["cargo", "metadata", "--format-version", "1", "--locked"]
for t in target:
    command += ["--filter-platform", t]
meta = json.loads(subprocess.run(command, check=True, capture_output=True).stdout)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}

# Only what ends up in the program: not build scripts' or tests' own needs.
used, todo = set(), [meta["resolve"]["root"]]
while todo:
    at = todo.pop()
    if at in used:
        continue
    used.add(at)
    todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
used.remove(meta["resolve"]["root"])

out = ["A Hole in the Noise is built with the work of many other people. Their licences follow.\n"]
for p in sorted((packages[i] for i in used), key=lambda p: (p["name"], p["version"])):
    out.append("=" * 78 + f"\n{p['name']} {p['version']}    {p['license'] or 'see below'}\n{p['repository'] or ''}\n")
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")):
            out.append(f"--- {f.name}\n" + f.read_text(encoding="utf-8", errors="replace"))
pathlib.Path(sys.argv[1]).write_text("\n".join(out), encoding="utf-8")
print(len(used), "packages")
