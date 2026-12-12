#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Draws the README's "How it works" diagram, once per language, into
docs/assets/readme/how[-<lang>].svg and its still version how[-<lang>]-still.svg.

A dark card, the same in both themes, read top to bottom so that it stays legible on
a phone: the screen capture on the PC, the question "What changed?", its three answers
side by side (nothing is sent; exact tiles; video tiles), the encrypted link, the
Wi-Fi or USB-C between it and the receiver in the browser, and the canvas on the
device. Its connectors flow and pixel tiles travel down the link, only under
prefers-reduced-motion: no-preference; the still version has no motion at all.
Text is drawn as paths (outline.py); the texts are in diagram_texts.py.

Usage: scripts/readme-assets/diagram.py [output directory] [language...]
"""
import sys
from pathlib import Path

from diagram_texts import DIAGRAM
from features import FACES, fit, icon_path, wrap
from outline import ROOT, Face, Mixed

W, MARGIN = 440, 20
CX = W / 2
BLUE, WHITE, GREY, FILL, BOX = "#5ea2ff", "#ffffff", "#9198a1", "#0b0d12", "#11151c"
HEADER = "<!-- SPDX-License-Identifier: CC-BY-4.0 -->\n"
ICONS = {"capture": "os", "link": "lock", "via": "link", "receiver": "browser", "canvas": "touch"}
NODE_X, NODE_W, NODE_H = 70, 300, 64
COL_W, COL_GAP = 126, 11  # the three answers
TILE_RUN = 3  # tiles travelling down the link


class Drawing:
    def __init__(self, spec):
        head, body, self.scale, self.stroke = FACES[spec["font"]]
        self.title = Mixed(Face(head, "t"), Face("geist", "u"))
        self.text = Mixed(Face(body, "d"), Face("geist-regular", "v"))
        self.parts = []

    def box(self, x, y, w, h, stroke=WHITE, stroke_opacity=".12", extra=""):
        self.parts.append(f'<rect x="{x:g}" y="{y:g}" width="{w:g}" height="{h:g}" rx="10" fill="{BOX}" '
                          f'stroke="{stroke}" stroke-opacity="{stroke_opacity}"{extra}/>')

    def line(self, x1, y1, x2, y2):
        self.parts.append(f'<path class="ln" d="M{x1:g} {y1:g}L{x2:g} {y2:g}" stroke="{BLUE}" stroke-width="1.6" '
                          'stroke-dasharray="2 5" stroke-linecap="round" fill="none"/>')

    def icon(self, name, x, y, size):
        self.parts.append(f'<use href="#i-{name}" fill="{BLUE}" shape-rendering="crispEdges" '
                          f'transform="translate({x:g} {y:g}) scale({size / 70:g})"/>')

    def node(self, pair, icon, y):
        """A box of the main flow: its icon, title and second line."""
        title, sub = pair
        self.box(NODE_X, y, NODE_W, NODE_H)
        self.icon(ICONS[icon], NODE_X + 16, y + 21, 22)
        x, width = NODE_X + 50, NODE_W - 66
        self.parts.append(self.title.run(title, x, y + 28, fit(self.title, title, 18 * self.scale, width),
                                         WHITE, self.stroke))
        self.parts.append(self.text.run(sub, x, y + 50, fit(self.text, sub, 15 * self.scale, width), GREY))
        return y + NODE_H

    def lines(self, face, text, size, width):
        return wrap(face, text, size, width) if text else ([], size)

    def answers(self, branches, y):
        """The three answers side by side, as tall as the tallest."""
        inner = COL_W - 16
        laid = []
        for edge, title, sub in branches:
            laid.append((self.lines(self.text, edge, 15 * self.scale, inner),
                         self.lines(self.title, title, 16 * self.scale, inner),
                         self.lines(self.text, sub, 15 * self.scale, inner)))
        height = max(16 + len(e[0]) * 18 + 8 + len(t[0]) * 20 + len(s[0]) * 18 + 12 for e, t, s in laid)
        for i, ((edge, e_size), (title, t_size), (sub, s_size)) in enumerate(laid):
            x = MARGIN + i * (COL_W + COL_GAP)
            dim = ' opacity=".5"' if i == 0 else ""  # nothing is sent: the way not taken
            self.parts.append(f"<g{dim}>")
            self.box(x, y, COL_W, height)
            ty = y + 24
            for line in edge:
                self.parts.append(self.text.run(line, x + 8, ty, e_size, BLUE))
                ty += 18
            ty += 8
            for line in title:
                self.parts.append(self.title.run(line, x + 8, ty, t_size, WHITE, self.stroke))
                ty += 20
            for line in sub:
                self.parts.append(self.text.run(line, x + 8, ty, s_size, GREY))
                ty += 18
            self.parts.append("</g>")
        return y + height

    def question(self, text, y):
        """The question, in a box outlined in blue, with a pixel at each corner."""
        w, h = 240, 46
        x = CX - w / 2
        self.box(x, y, w, h, BLUE, ".7")
        for px, py in ((x - 2, y - 2), (x + w - 2, y - 2), (x - 2, y + h - 2), (x + w - 2, y + h - 2)):
            self.parts.append(f'<rect x="{px:g}" y="{py:g}" width="4" height="4" fill="{BLUE}"/>')
        size = fit(self.title, text, 17 * self.scale, w - 24)
        width = self.title.width(text, size)
        self.parts.append(self.title.run(text, CX - width / 2, y + 29, size, WHITE, self.stroke))
        return y + h


def diagram(code, still=False):
    spec = DIAGRAM[code]
    d = Drawing(spec)
    y = d.node(spec["capture"], "capture", 24)
    d.line(CX, y, CX, y + 28)
    y = d.question(spec["question"], y + 28)
    # The question branches into its three answers.
    cols = [MARGIN + i * (COL_W + COL_GAP) + COL_W / 2 for i in range(3)]
    d.line(CX, y, CX, y + 14)
    d.line(cols[0], y + 14, cols[2], y + 14)
    for c in cols:
        d.line(c, y + 14, c, y + 30)
    y = d.answers(spec["branches"], y + 30)
    # Exact and video tiles join the link; nothing is sent goes nowhere.
    d.line(cols[1], y, cols[1], y + 14)
    d.line(cols[2], y, cols[2], y + 14)
    d.line(cols[1], y + 14, cols[2], y + 14)
    d.line(CX, y + 14, CX, y + 34)
    y = d.node(spec["link"], "link", y + 34)
    # Wi-Fi or USB-C, with tiles travelling down to the receiver.
    run = 70
    d.line(CX, y, CX, y + run)
    d.icon(ICONS["via"], CX + 16, y + run / 2 - 10, 20)
    via_size = fit(d.text, spec["via"], 15 * d.scale, W - MARGIN - CX - 46)
    d.parts.append(d.text.run(spec["via"], CX + 44, y + run / 2 + 5, via_size, BLUE))
    if not still:
        d.parts.append("".join(f'<rect class="t t{i}" x="{CX - 4:g}" y="{y + 2:g}" width="8" height="8" fill="{BLUE}"/>'
                               for i in range(TILE_RUN)))
    y = d.node(spec["receiver"], "receiver", y + run)
    d.line(CX, y, CX, y + 28)
    y = d.node(spec["canvas"], "canvas", y + 28)
    height = y + 24
    icons = "".join(f'<path id="i-{name}" d="{icon_path(name)}"/>' for name in sorted(set(ICONS.values())))
    style = "" if still else (
        "<style>.t{display:none}@media (prefers-reduced-motion:no-preference){"
        ".ln{animation:flow 1.4s linear infinite}"
        ".t{display:inline;animation:tile 2.1s linear infinite}.t1{animation-delay:.7s}.t2{animation-delay:1.4s}}"
        "@keyframes flow{to{stroke-dashoffset:-14}}"
        f"@keyframes tile{{0%{{transform:translateY(0);opacity:0}}15%{{opacity:1}}80%{{opacity:1}}"
        f"100%{{transform:translateY({run - 12}px);opacity:0}}}}</style>")
    label = spec["label"]
    return (f'{HEADER}<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{height:g}" '
            f'viewBox="0 0 {W} {height:g}" role="img" aria-label="{label}"><title>{label}</title>{style}'
            f'<defs>{icons}{d.title.defs()}{d.text.defs()}</defs>'
            f'<rect x=".75" y=".75" width="{W - 1.5}" height="{height - 1.5:g}" rx="16" fill="{FILL}" '
            'stroke="#ffffff" stroke-opacity=".14" stroke-width="1.5"/>' + "".join(d.parts) + "</svg>\n")


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "docs/assets/readme"
    codes = sys.argv[2:] or list(DIAGRAM)
    out.mkdir(parents=True, exist_ok=True)
    for code in codes:
        suffix = "" if code == "en" else f"-{code}"
        for name, still in ((f"how{suffix}.svg", False), (f"how{suffix}-still.svg", True)):
            (out / name).write_text(diagram(code, still), encoding="utf-8")
            print("wrote", out / name, f"{(out / name).stat().st_size // 1024} KiB")


if __name__ == "__main__":
    main()
