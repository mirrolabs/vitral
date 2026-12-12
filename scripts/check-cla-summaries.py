#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Checks the translated summaries of the Contributor License Agreement.

The CLA workflow (.github/workflows/cla.yml) accepts one sentence, word for
word, as a signature. This script fails if:

1. the workflow's `custom-pr-sign-comment` and the sentence its `if:` accepts
   differ, or CLA.md or CONTRIBUTING.md do not hold that sentence;
2. a summary in docs/cla is missing for one of the 18 languages, or does not
   hold the sentence word for word, or does not link to CLA.md;
3. the bot's comment does not link to every summary, or docs/cla holds a file
   for a language not listed here.

Usage: scripts/check-cla-summaries.py   (from anywhere; exits non-zero on a violation)
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github" / "workflows" / "cla.yml"
SUMMARIES = ROOT / "docs" / "cla"

# The product's languages; English is docs/cla/README.md.
LANGUAGES = [
    "en", "es", "pt", "fr", "de", "it", "nl", "pl", "ru", "uk",
    "tr", "zh", "zh-TW", "ja", "ko", "id", "vi", "hi",
]


def summary_file(lang: str) -> str:
    return "README.md" if lang == "en" else f"{lang}.md"


def main() -> int:
    errors = []
    workflow = WORKFLOW.read_text(encoding="utf-8")

    found = re.findall(r"^\s*custom-pr-sign-comment:\s*'([^']+)'\s*$", workflow, re.M)
    if len(found) != 1:
        print(f"{WORKFLOW.relative_to(ROOT)}: expected one quoted custom-pr-sign-comment")
        return 1
    sentence = found[0]

    if f"github.event.comment.body == '{sentence}'" not in workflow:
        errors.append(f"{WORKFLOW.relative_to(ROOT)}: the `if:` does not accept {sentence!r}")
    for name in ("CLA.md", "CONTRIBUTING.md"):
        if sentence not in (ROOT / name).read_text(encoding="utf-8"):
            errors.append(f"{name}: does not hold the signing sentence {sentence!r}")

    expected = {summary_file(lang) for lang in LANGUAGES}
    for lang in LANGUAGES:
        name = summary_file(lang)
        path = SUMMARIES / name
        rel = path.relative_to(ROOT)
        if not path.is_file():
            errors.append(f"{rel}: missing (summary in {lang})")
            continue
        text = path.read_text(encoding="utf-8")
        if sentence not in text:
            errors.append(f"{rel}: does not hold the signing sentence word for word")
        if "](../../CLA.md)" not in text:
            errors.append(f"{rel}: does not link to CLA.md")
        if f"/blob/main/docs/cla/{name})" not in workflow:
            errors.append(f"{WORKFLOW.relative_to(ROOT)}: the bot's comment does not link to {rel}")

    for path in sorted(SUMMARIES.glob("*.md")):
        if path.name not in expected:
            errors.append(f"{path.relative_to(ROOT)}: not one of the 18 languages")

    for error in errors:
        print(error)
    if not errors:
        print(f"CLA summaries: {len(LANGUAGES)} languages, signing sentence {sentence!r}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
