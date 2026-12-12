#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Writes the licenses of the third-party code in Vitral's programs, to ship
with a package (scripts/package-downloads.sh, the Binaries workflow).

For every crate the given programs are built from, on the given target, except
the workspace's own: its name, version, license and repository, and the text
of each license file it publishes (LICENSE*, LICENCE*, COPYING*, NOTICE*).
Build-time and test-only dependencies are left out: they are not in the
programs.

A program is a binary target, or a crate built as a library for another
program to load (a cdylib), named by its package: vitral-web, the browser
receiver's WebAssembly module. Each `--also` starts another target and its
programs, such as the browser receiver a package carries in `web/`. Each
target gets its own list of crates; every crate's license files are written
once.

Usage: scripts/third-party-licenses.py <target-triple> <program>...
           [--also <target-triple> <program>...]... > FILE
  e.g. scripts/third-party-licenses.py x86_64-pc-windows-msvc vitral vitral-windows \
           --also wasm32-unknown-unknown vitral-web
Needs cargo, and the crates fetched (cargo fetch).
"""
import json
import os
import subprocess
import sys

LICENSE_FILE_PREFIXES = ("license", "licence", "copying", "notice", "unlicense")


def metadata(target):
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)


def shipped(meta, programs):
    """The ids of the packages the programs are built from, theirs included."""
    roots, found = set(), set()
    for package in meta["packages"]:
        for target in package["targets"]:
            if "bin" in target["kind"] and target["name"] in programs:
                found.add(target["name"])
                roots.add(package["id"])
            if "cdylib" in target["kind"] and package["name"] in programs:
                found.add(package["name"])
                roots.add(package["id"])
    missing = set(programs) - found
    if missing:
        sys.exit(f"third-party-licenses: no program named {', '.join(sorted(missing))}")
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), list(roots)
    while todo:
        current = todo.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            # Only what is compiled into the program: not build scripts' or
            # tests' dependencies.
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    return seen


def license_files(package):
    folder = os.path.dirname(package["manifest_path"])
    names = sorted(
        name
        for name in os.listdir(folder)
        if name.lower().startswith(LICENSE_FILE_PREFIXES) and os.path.isfile(os.path.join(folder, name))
    )
    if package.get("license_file"):
        named = os.path.normpath(os.path.join(folder, package["license_file"]))
        if os.path.isfile(named) and os.path.basename(named) not in names:
            names.append(os.path.relpath(named, folder))
    return [(name, os.path.join(folder, name)) for name in names]


def groups(args):
    """The targets with their programs: `<target> <program>...`, split at `--also`."""
    result, current = [], []
    for arg in args + ["--also"]:
        if arg != "--also":
            current.append(arg)
            continue
        if len(current) < 2:
            sys.exit(__doc__)
        result.append((current[0], set(current[1:])))
        current = []
    return result


def crates(target, programs):
    """The third-party packages the programs are built from on the target, sorted."""
    meta = metadata(target)
    members = set(meta["workspace_members"])
    ids = shipped(meta, programs)
    return sorted(
        (p for p in meta["packages"] if p["id"] in ids and p["id"] not in members),
        key=lambda p: (p["name"], p["version"]),
    )


def main():
    builds = [(target, programs, crates(target, programs)) for target, programs in groups(sys.argv[1:])]
    # The same bytes on every system, whatever its console's encoding.
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    rule = "=" * 78
    names = [", ".join(sorted(programs)) + f" ({target})" for target, programs, _ in builds]
    print("Third-party code in Vitral's programs " + "; ".join(names))
    print()
    print("Vitral itself is licensed under the AGPL-3.0-only (LICENSES/AGPL-3.0-only.txt).")
    print("It is built with the following crates, each under its own license, whose")
    print("notices follow; each can be used under a permissive license")
    print("(scripts/check-licenses.py checks it).")
    for name, (_, _, packages) in zip(names, builds):
        print()
        if len(builds) > 1:
            print(f"Built into {name}:")
        for p in packages:
            print(f"  {p['name']} {p['version']}  ({p.get('license') or 'see its license file'})")
    # Each crate's notices once, however many targets are built from it.
    unique = {p["id"]: p for _, _, packages in builds for p in packages}
    for p in sorted(unique.values(), key=lambda p: (p["name"], p["version"])):
        print()
        print(rule)
        print(f"{p['name']} {p['version']}")
        print(f"License: {p.get('license') or 'see below'}")
        if p.get("repository"):
            print(f"Repository: {p['repository']}")
        if p.get("authors"):
            print(f"Authors: {', '.join(p['authors'])}")
        files = license_files(p)
        if not files:
            print()
            print(f"This crate publishes no license file; it is licensed under {p.get('license')},")
            print("whose standard text applies, with the authors above as copyright holders.")
        for name, path in files:
            print()
            print(f"--- {name} ---")
            with open(path, encoding="utf-8", errors="replace") as f:
                print(f.read().rstrip())


if __name__ == "__main__":
    main()
