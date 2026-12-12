#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Checks the README and its translations (docs/readme/README.<lang>.md).

1. A translation exists for each language the product uses.
2. Every README opens with the banner as its only heading of level 1, in its own
   language (banner[-<lang>]-dark.svg and banner[-<lang>]-light.svg, each titled with
   the alternative text "Vitral — <tagline>"), then the language bar: all languages, each named in its
   own script, the current one in bold and the others linked to their file. No other
   list of languages repeats it: no second set of links to the READMEs (such as a
   table), and no section named "Languages" in any language. A translation says, before
   its first section, that the English README is the reference.
3. Every relative link and image resolves, and every #anchor names a heading of
   the file it points to.
4. The Features section is its image (features[-<lang>].svg, with alternative text),
   features[-<lang>]-still.svg under prefers-reduced-motion: reduce, and a closed
   <details> listing the 12 features as text.
5. "How it works" is its drawn diagram (how[-<lang>].svg, with alternative text, and
   how[-<lang>]-still.svg under prefers-reduced-motion: reduce), not a Mermaid block.
6. Each translation has as many sections (## headings) as the English README, the
   same code blocks, and its own support button; its vitral.sh links go to the site's
   page in its language.

Usage: scripts/check-readmes.py   (exits non-zero on a problem)
"""
import re
import sys
import unicodedata
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parent.parent

# Code, name in its own script, path of vitral.sh's page in that language.
LANGS = [
    ("en", "English", "/en/"),
    ("es", "Español", "/"),
    ("pt", "Português (Brasil)", "/pt/"),
    ("fr", "Français", "/fr/"),
    ("de", "Deutsch", "/de/"),
    ("it", "Italiano", "/it/"),
    ("nl", "Nederlands", "/nl/"),
    ("pl", "Polski", "/pl/"),
    ("ru", "Русский", "/ru/"),
    ("uk", "Українська", "/uk/"),
    ("tr", "Türkçe", "/tr/"),
    ("zh", "简体中文", "/zh/"),
    ("zh-TW", "繁體中文", "/zh-tw/"),
    ("ja", "日本語", "/ja/"),
    ("ko", "한국어", "/ko/"),
    ("id", "Bahasa Indonesia", "/id/"),
    ("vi", "Tiếng Việt", "/vi/"),
    ("hi", "हिन्दी", "/hi/"),
]

# "Languages" in each language: no section of that name, since the bar under the banner
# is the one list of languages.
LANGUAGES_HEADINGS = {
    "languages", "idiomas", "langues", "sprachen", "lingue", "talen", "języki", "языки",
    "мови", "diller", "语言", "語言", "言語", "언어", "bahasa", "ngôn ngữ", "भाषाएँ",
}

FENCE = re.compile(r"^(```|~~~)")
HTML_REF = re.compile(r'\b(?:href|src|srcset)="([^"]*)"')
MD_REF = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)\)")
BAR_LINK = re.compile(r'<a href="([^"]*)">([^<]*)</a>')


def readme(code):
    return ROOT / ("README.md" if code == "en" else f"docs/readme/README.{code}.md")


def split_fences(text):
    """The file's lines outside fenced code, and its fenced blocks by language."""
    prose, blocks, block, lang = [], [], None, None
    for line in text.split("\n"):
        if FENCE.match(line):
            if block is None:
                block, lang = [], line[3:].strip()
            else:
                blocks.append((lang, "\n".join(block)))
                block = None
            continue
        (prose if block is None else block).append(line)
    return prose, blocks


def slug(heading):
    """The anchor GitHub gives a heading."""
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)
    text = re.sub(r"[`*_]", "", text).strip().lower()
    kept = "".join(
        c for c in text
        if c in " -_" or unicodedata.category(c)[0] in "LMN"
    )
    return kept.replace(" ", "-")


def anchors(path, cache={}):
    if path not in cache:
        prose, _ = split_fences(path.read_text(encoding="utf-8"))
        seen, found = {}, set()
        for line in prose:
            m = re.match(r"#{1,6}\s+(.*?)\s*#*\s*$", line)
            if not m:
                continue
            base = slug(m.group(1))
            n = seen.get(base, 0)
            seen[base] = n + 1
            found.add(base if n == 0 else f"{base}-{n}")
        for m in re.finditer(r'<a\s+(?:name|id)="([^"]+)"', path.read_text(encoding="utf-8")):
            found.add(m.group(1))
        cache[path] = found
    return cache[path]


def check_refs(path, prose, problems):
    for line in prose:
        refs = HTML_REF.findall(line) + MD_REF.findall(line)
        for ref in refs:
            for target in ref.split(","):  # srcset may list several
                target = target.strip().split(" ")[0]
                parts = urlsplit(target)
                if parts.scheme or target.startswith("//") or not target:
                    continue
                file = path if not parts.path else (path.parent / unquote(parts.path)).resolve()
                if not file.exists():
                    problems.append(f"{rel(path)}: {target} does not exist")
                    continue
                frag = unquote(parts.fragment)
                if frag and file.suffix == ".md" and frag not in anchors(file):
                    problems.append(f"{rel(path)}: {target}: no heading with anchor #{frag}")


def check_top(code, path, text, problems):
    """The banner as the only h1, the language bar under it, the note of a translation,
    and no other list of languages."""
    top = text.split("\n## ", 1)[0]
    h1 = re.search(r"<h1\b.*?</h1>", text, re.S)
    count = len(re.findall(r"<h1\b", text))
    if count != 1 or any(line.startswith("# ") for line in split_fences(text)[0]):
        problems.append(f"{rel(path)}: {count} <h1>, there must be one: the banner")
    elif "<picture>" not in h1.group(0) or 'alt="Vitral — ' not in h1.group(0):
        problems.append(f"{rel(path)}: the <h1> is not the banner with alt=\"Vitral — ...\"")
    else:
        check_banner(code, path, h1.group(0), problems)
    bar = re.match(r'\s*<p align="center"><sub>(.*?)</sub></p>', text[h1.end():] if h1 else "", re.S)
    if not bar:
        problems.append(f"{rel(path)}: no language bar right under the banner")
    else:
        bar = bar.group(1)
        links = {name: href for href, name in BAR_LINK.findall(bar)}
        for other, name, _ in LANGS:
            if other == code:
                if f"<b>{name}</b>" not in bar:
                    problems.append(f"{rel(path)}: language bar lacks <b>{name}</b>")
            elif name not in links:
                problems.append(f"{rel(path)}: language bar lacks a link to {name}")
            elif (path.parent / links[name]).resolve() != readme(other).resolve():
                problems.append(f"{rel(path)}: language bar links {name} to {links[name]}")
    # Another list of languages: a table, or a second bar, linking several READMEs.
    others = {name for other, name, _ in LANGS if other != code}
    listed = [name for _, name in BAR_LINK.findall(text) if name in others]
    if len(listed) != len(others):
        problems.append(f"{rel(path)}: languages linked {len(listed)} times, once is the bar")
    for line in split_fences(text)[0]:
        heading = re.match(r"#{1,6}\s+(.*?)\s*$", line)
        if heading and heading.group(1).strip().lower() in LANGUAGES_HEADINGS:
            problems.append(f"{rel(path)}: a section \"{heading.group(1)}\": the bar under "
                            "the banner is the one list of languages")
    if code != "en" and "../../README.md" not in top:
        problems.append(f"{rel(path)}: no note pointing to the English README at the top")


def check_banner(code, path, h1, problems):
    """The banner in the README's own language: banner[-<lang>]-dark.svg for a dark
    page, banner[-<lang>]-light.svg otherwise, each titled with the README's
    alternative text."""
    suffix = "" if code == "en" else f"-{code}"
    source = re.search(r'<source media="\(prefers-color-scheme: dark\)" srcset="([^"]*)">', h1)
    img = re.search(r'<img src="([^"]*)" alt="([^"]*)"', h1)
    wanted = {"dark": source.group(1) if source else "", "light": img.group(1) if img else ""}
    for theme, ref in wanted.items():
        name = f"banner{suffix}-{theme}.svg"
        if Path(urlsplit(ref).path).name != name:
            problems.append(f"{rel(path)}: the banner's {theme} image is {ref or 'missing'}, not {name}")
            continue
        file = (path.parent / unquote(urlsplit(ref).path)).resolve()
        title = re.search(r"<title>([^<]*)</title>", file.read_text(encoding="utf-8")) if file.exists() else None
        if img and title and title.group(1) != img.group(2):
            problems.append(f"{rel(path)}: {name} is titled \"{title.group(1)}\", "
                            f"its alternative text is \"{img.group(2)}\"")


def find_picture(name, code, path, text, problems):
    """The <picture> of name[-<lang>].svg, with its still version under reduced motion
    and alternative text; None, a problem noted, if there is none."""
    suffix = "" if code == "en" else f"-{code}"
    pictures = re.finditer(r"<picture>\s*<source ([^>]*)>\s*<img ([^>]*)>\s*</picture>", text)
    picture = next((p for p in pictures if f"/{name}{suffix}.svg" in p.group(2)), None)
    if not picture:
        problems.append(f"{rel(path)}: no <picture> of {name}{suffix}.svg")
        return None
    source, img = picture.groups()
    if ('media="(prefers-reduced-motion: reduce)"' not in source
            or f"{name}{suffix}-still.svg" not in source):
        problems.append(f"{rel(path)}: {name}{suffix}.svg has no still version under reduced motion")
    if 'alt="' not in img or 'alt=""' in img:
        problems.append(f"{rel(path)}: {name}{suffix}.svg has no alternative text")
    return picture


def check_diagram(code, path, text, blocks, problems):
    """"How it works" is the drawn diagram (how[-<lang>].svg), not a Mermaid block."""
    find_picture("how", code, path, text, problems)
    if any(lang == "mermaid" for lang, _ in blocks):
        problems.append(f"{rel(path)}: a Mermaid block; the drawn diagram replaces it")


def check_features(code, path, text, problems):
    """The Features image in its <picture> (the still one under reduced motion), and
    the closed list of the 12 features under it, as text."""
    picture = find_picture("features", code, path, text, problems)
    if not picture:
        return
    after = text[picture.end():]
    listed = re.match(r"\s*</p>\s*<details>\s*<summary>[^<]+</summary>\s*((?:- \*\*.*\n)+)\s*</details>", after)
    if not listed or len(listed.group(1).strip().split("\n")) != 12:
        problems.append(f"{rel(path)}: no closed list of the 12 features under the image")
    if "icons/" in text:
        problems.append(f"{rel(path)}: still shows feature icons, the image replaces them")


def rel(path):
    return path.relative_to(ROOT)


def main():
    problems = []
    english = readme("en").read_text(encoding="utf-8")
    en_prose, en_blocks = split_fences(english)
    en_sections = sum(1 for line in en_prose if line.startswith("## "))
    en_shell = [b for _, b in en_blocks]

    for code, _, site in LANGS:
        path = readme(code)
        if not path.exists():
            problems.append(f"{rel(path)} is missing")
            continue
        text = path.read_text(encoding="utf-8")
        prose, blocks = split_fences(text)
        check_top(code, path, text, problems)
        check_features(code, path, text, problems)
        check_diagram(code, path, text, blocks, problems)
        check_refs(path, prose, problems)
        for url in re.findall(r"https://vitral\.sh[^\s\"')]*", text):
            if urlsplit(url).path not in (site, ""):
                problems.append(f"{rel(path)}: {url} is not vitral.sh's page in this language ({site})")
        coffee = "coffee.svg" if code == "en" else f"coffee-{code}.svg"
        if f"/{coffee}\"" not in text:
            problems.append(f"{rel(path)}: does not show its support button {coffee}")
        if code == "en":
            continue
        sections = sum(1 for line in prose if line.startswith("## "))
        if sections != en_sections:
            problems.append(f"{rel(path)}: {sections} sections, the English README has {en_sections}")
        if [b for _, b in blocks] != en_shell:
            problems.append(f"{rel(path)}: its code blocks differ from the English README's")

    for problem in problems:
        print(problem)
    print(f"{len(LANGS)} READMEs checked, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
