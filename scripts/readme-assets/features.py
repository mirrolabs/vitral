#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Draws the README's Features image, once per language, into
docs/assets/readme/features[-<lang>].svg, and its still version, features[-<lang>]-still.svg,
which the README shows instead under prefers-reduced-motion: reduce.

The image is a dark card that shows the 12 features one after another: each one's
pixel icon, title and short description for SLOT seconds, a pixel dissolve between
them, a counter and a row of 12 squares that marks the current one; then it loops.
Where motion is not wanted (prefers-reduced-motion), or where the image does not
animate at all, it shows a still grid of the 12 icons and titles instead: the grid is
the default, and the animation replaces it only under prefers-reduced-motion:
no-preference. Text is drawn as paths (outline.py); the texts are in feature_texts.py.

Usage: scripts/readme-assets/features.py [output directory] [language...]
"""
import re
import sys
from pathlib import Path

from feature_texts import FEATURES
from outline import ROOT, Face, Mixed

ICONS = ["screens", "text", "video", "extend", "touch", "sound",
         "link", "lock", "private", "languages", "os", "browser"]
W, H = 640, 300
SLOT = 2.5  # seconds each feature shows
CYCLE = SLOT * len(ICONS)
BLUE, WHITE, GREY, DIM, FILL = "#5ea2ff", "#ffffff", "#9198a1", "#262b34", "#0b0d12"
HEADER = "<!-- SPDX-License-Identifier: CC-BY-4.0 -->\n"

# Per font: the faces of titles and descriptions, their size against Geist, and the
# stroke (font units) that makes a regular face as heavy as Geist Medium for titles.
FACES = {
    "geist": ("geist", "geist-regular", 1.0, 0),
    "inter": ("inter", "inter-regular", 1.0, 0),
    "devanagari": ("devanagari", "devanagari", 0.97, 22),
}
for cjk in ("cjk-jp", "cjk-kr", "cjk-sc", "cjk-tc"):
    FACES[cjk] = (cjk, cjk, 0.92, 22)

# The pixel dissolve: blocks, a shade lighter than the card, sweep diagonally over the
# content just before each change of feature and off it just after. A block of delay
# d covers from COVER seconds before d to d, so every block covers the change itself.
BLOCK, AREA = 16, (16, 16, 624, 240)  # x0, y0, x1, y1
SWEEP = 10  # delay classes: 0.02, 0.04 ... 0.2 s
COVER = 0.24
TINT = "#0d1320"


def sweep_class(c, r, cols, rows):
    """A block's delay class: its place on the diagonal, give or take two classes, so
    that the edge of the sweep breaks up into pixels."""
    k = (c + r) * SWEEP // (cols + rows - 1) + (c * 73 + r * 151) % 5 - 2
    return min(max(k, 0), SWEEP - 1)


def icon_path(name):
    """A feature icon's squares, on its 70-unit grid, as one path."""
    text = (ROOT / f"docs/assets/readme/icons/{name}.svg").read_text()
    rects = re.findall(r'<rect x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)"', text)
    return "".join(f"M{x} {y}h{w}v{h}h-{w}z" for x, y, w, h in rects)


def icon_defs():
    """Each icon once, for the carousel and the grid to place."""
    return "".join(f'<path id="i-{name}" d="{icon_path(name)}"/>' for name in ICONS)


def icon(name, x, y, size):
    return (f'<use href="#i-{name}" fill="{BLUE}" shape-rendering="crispEdges" '
            f'transform="translate({x:g} {y:g}) scale({size / 70:g})"/>')


def fit(face, text, size, width):
    """`size`, made smaller until `text` fits in `width`."""
    while face.width(text, size) > width and size > 8:
        size -= 0.5
    return size


def wrap(face, text, size, width):
    """`text` in at most two lines of `width`, broken at spaces, else after hyphens,
    or anywhere in scripts without either; then smaller until both fit."""
    if face.width(text, size) <= width:
        return [text], size
    if " " in text:
        units, sep = text.split(" "), " "
    elif "-" in text:
        units, sep = re.findall(r"[^-]*-|[^-]+$", text), ""
    else:
        units, sep = list(text), ""
    best = None
    for i in range(1, len(units)):
        lines = [sep.join(units[:i]), sep.join(units[i:])]
        widest = max(face.width(line, size) for line in lines)
        if best is None or widest < best[0]:
            best = (widest, lines)
    lines = best[1]
    while max(face.width(line, size) for line in lines) > width and size > 8:
        size -= 0.5
    return lines, size


def centred(face, text, cx, y, size, fill, stroke=0):
    return face.run(text, cx - face.width(text, size) / 2, y, size, fill, stroke)


def carousel(spec, title, desc, mono):
    _, _, scale, stroke = FACES[spec["font"]]
    out = []
    for i, (name, (head, body)) in enumerate(zip(ICONS, spec["items"])):
        t_size = fit(title, head, 30 * scale, W - 64)
        d_size = fit(desc, body, 19 * scale, W - 64)
        out.append(
            f'<g class="f f{i}">'
            + mono.run(f"{i + 1:02d} / {len(ICONS)}", 28, 36, 12, GREY)
            + icon(name, W / 2 - 28, 62, 56)
            + centred(title, head, W / 2, 168, t_size, WHITE, stroke)
            + centred(desc, body, W / 2, 205, d_size, GREY)
            + "</g>")
    x0 = W / 2 - (len(ICONS) * 14 - 6) / 2
    squares = "".join(f'<rect x="{x0 + i * 14:.1f}" y="252" width="8" height="8" fill="{DIM}"/>'
                      for i in range(len(ICONS)))
    marker = f'<rect class="pm" x="{x0:.1f}" y="252" width="8" height="8" fill="{BLUE}"/>'
    x_a, y_a, x_b, y_b = AREA
    cols, rows = (x_b - x_a) // BLOCK, (y_b - y_a) // BLOCK
    # One group per delay class, each block a use of the same square.
    groups = [[] for _ in range(SWEEP)]
    for r in range(rows):
        for c in range(cols):
            groups[sweep_class(c, r, cols, rows)].append(
                f'<use href="#q" x="{x_a + c * BLOCK}" y="{y_a + r * BLOCK}"/>')
    blocks = "".join(f'<g class="b b{k}">{"".join(g)}</g>' for k, g in enumerate(groups))
    return ('<g class="car">' + "".join(out)
            + f'<g shape-rendering="crispEdges">{squares}{marker}</g>'
            + f'<g shape-rendering="crispEdges" fill="{TINT}">{blocks}</g></g>')


def grid(spec, title):
    """The still image: 3 columns and 4 rows of icons and titles."""
    _, _, scale, stroke = FACES[spec["font"]]
    out = []
    for i, (name, (head, _)) in enumerate(zip(ICONS, spec["items"])):
        x, y = 28 + (i % 3) * 200, (H - 3 * 62 - 26) / 2 + (i // 3) * 62
        lines, size = wrap(title, head, 15 * scale, 152)
        top = y + 17 if len(lines) == 1 else y + 9
        out.append(icon(name, x, y, 26) + "".join(
            title.run(line, x + 36, top + k * 19, size, WHITE, stroke) for k, line in enumerate(lines)))
    return '<g class="grid">' + "".join(out) + "</g>"


def style():
    n = len(ICONS)
    delays = "".join(f".f{i}{{animation-delay:{i * SLOT:g}s}}" for i in range(1, n))
    sweep = "".join(f".b{k}{{animation-delay:{(k + 1) * 0.02:.2f}s}}" for k in range(SWEEP))
    cover = 100 * (1 - COVER / SLOT)
    steps = "".join(f"{100 * i / n:.4f}%{{transform:translateX({14 * i}px)}}" for i in range(n))
    return ("<style>.car,.b{display:none}.f{opacity:0}"
            "@media (prefers-reduced-motion:no-preference){"
            ".grid{display:none}.car,.b{display:inline}"
            f".f{{animation:f {CYCLE:g}s step-end infinite}}{delays}"
            f".b{{opacity:0;animation:b {SLOT:g}s step-end infinite}}{sweep}"
            f".pm{{animation:pm {CYCLE:g}s step-end infinite}}}}"
            f"@keyframes f{{0%{{opacity:1}}{100 / n:.4f}%{{opacity:0}}}}"
            f"@keyframes b{{0%{{opacity:0}}{cover:.2f}%{{opacity:1}}100%{{opacity:1}}}}"
            f"@keyframes pm{{{steps}}}</style>")


def features(code, still=False):
    """The animated image, or with `still` the grid alone, for the README's <picture>
    to show under prefers-reduced-motion: reduce."""
    spec = FEATURES[code]
    head_font, body_font, _, _ = FACES[spec["font"]]
    # Characters a face lacks, such as Latin letters in Devanagari, come from Geist.
    title = Mixed(Face(head_font, "t"), Face("geist", "u"))
    desc = Mixed(Face(body_font, "d"), Face("geist-regular", "v"))
    mono = Face("geist-mono", "o")
    body = (f'<rect x=".75" y=".75" width="{W - 1.5}" height="{H - 1.5}" rx="16" fill="{FILL}" '
            'stroke="#ffffff" stroke-opacity=".14" stroke-width="1.5"/>' + grid(spec, title)
            + ("" if still else carousel(spec, title, desc, mono)))
    label = spec["label"] + ": " + "; ".join(head for head, _ in spec["items"])
    square = "" if still else f'<rect id="q" width="{BLOCK}" height="{BLOCK}"/>'
    defs = icon_defs() + square + title.defs() + desc.defs() + mono.defs()
    return (f'{HEADER}<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
            f'viewBox="0 0 {W} {H}" role="img" aria-label="{label}"><title>{label}</title>'
            f"{'' if still else style()}<defs>{defs}</defs>{body}</svg>\n")


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "docs/assets/readme"
    codes = sys.argv[2:] or list(FEATURES)
    out.mkdir(parents=True, exist_ok=True)
    for code in codes:
        suffix = "" if code == "en" else f"-{code}"
        for name, still in ((f"features{suffix}.svg", False), (f"features{suffix}-still.svg", True)):
            (out / name).write_text(features(code, still), encoding="utf-8")
            print("wrote", out / name, f"{(out / name).stat().st_size // 1024} KiB")


if __name__ == "__main__":
    main()
