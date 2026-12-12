#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Checks the licensing rules of the workspace (see LICENSING.md).

1. Every workspace crate declares "AGPL-3.0-only", and every file of the
   code that names a license (an SPDX identifier) names that one.
2. Every third-party dependency can be used under a permissive license, so that
   the copyright holders can offer the code under both the AGPL and commercial
   terms.

Usage: scripts/check-licenses.py   (needs cargo; exits non-zero on a violation)
"""
import json
import re
import subprocess
import sys

CRATE_LICENSE = "AGPL-3.0-only"

# Licenses that impose no copyleft obligation.
ALLOWED = {
    "MIT",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "BSD-1-Clause",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "Unicode-3.0",
    "Unlicense",
    "Zlib",
}


def satisfiable(expression):
    """True if an SPDX expression can be met using allowed licenses only."""
    expr = expression.replace("/", " OR ").strip()

    def alternatives(text):
        # Split at top-level OR, then each branch at top-level AND.
        depth, parts, start = 0, [], 0
        for i, ch in enumerate(text):
            depth += ch == "("
            depth -= ch == ")"
            if depth == 0 and text.startswith(" OR ", i):
                parts.append(text[start:i])
                start = i + 4
        parts.append(text[start:])
        return [p.strip() for p in parts]

    def branch_ok(branch):
        terms = re.split(r"\s+AND\s+", branch)
        for term in terms:
            term = term.strip()
            if term.startswith("(") and term.endswith(")"):
                if not any(branch_ok(a) for a in alternatives(term[1:-1])):
                    return False
            elif term not in ALLOWED:
                return False
        return True

    return any(branch_ok(a) for a in alternatives(expr))


def main():
    meta = json.loads(
        subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"])
    )
    packages = {p["id"]: p for p in meta["packages"]}
    members = set(meta["workspace_members"])
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    errors = []

    # 1. Declared licenses of the workspace crates.
    for pid in members:
        p = packages[pid]
        if p["license"] != CRATE_LICENSE:
            errors.append(f'{p["name"]}: license is {p["license"]!r}, expected {CRATE_LICENSE!r}')

    # 1b. The SPDX identifiers of the code's files.
    tracked = subprocess.check_output(["git", "ls-files", "crates", "scripts", "fuzz"], text=True)
    marker = "SPDX-License-Identifier:"
    for path in tracked.split():
        try:
            with open(path, encoding="utf-8") as f:
                head = f.read(400)
        except (UnicodeDecodeError, OSError):
            continue
        if marker in head:
            named = head.split(marker, 1)[1].split()[0]
            if named != CRATE_LICENSE:
                errors.append(f"{path}: SPDX identifier {named!r}, expected {CRATE_LICENSE!r}")

    # 2. Third-party licenses.
    for pid, p in packages.items():
        if pid in members:
            continue
        license_ = p.get("license")
        if not license_:
            errors.append(f'{p["name"]} {p["version"]}: no SPDX license declared')
        elif not satisfiable(license_):
            errors.append(f'{p["name"]} {p["version"]}: license {license_!r} is not permissive')

    if errors:
        print("License check failed:")
        for e in sorted(set(errors)):
            print(f"  - {e}")
        return 1
    third_party = len(packages) - len(members)
    print(f"License check passed: {len(members)} workspace crates, {third_party} dependencies.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
