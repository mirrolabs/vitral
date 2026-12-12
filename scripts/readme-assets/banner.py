#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Draws the README's banner, once per language, in a dark and a light theme, into
docs/assets/readme/banner[-<lang>]-dark.svg and banner[-<lang>]-light.svg: the pixel V,
the name, the tagline, a small line, a row of four chips and a PC with three devices,
each its own monitor. It assembles itself once (the blocks of the V drop in, the text
and devices fade in, the links flow) and shows still under prefers-reduced-motion: reduce.

The devices sit above the chips' row, never beside it, so that chips of any length have
room under them, at least GAP pixels below the devices at every moment of the motion.
A text too long for its room is drawn smaller, down to a floor; below it the script
fails rather than let text reach the devices or leave the card. Text is drawn as paths
(outline.py); the texts are in banner_texts.py and the chips' in feature_texts.py.

Usage: scripts/readme-assets/banner.py [output directory] [language...]
"""
import sys
from pathlib import Path

from banner_texts import BANNER
from feature_texts import FEATURES
from outline import ROOT, Face, Mixed

HEADER = "<!-- SPDX-License-Identifier: CC-BY-4.0 -->\n"
BLUE = [(0, 0), (1, 0), (0, 1), (1, 1), (1, 2), (2, 2), (1, 3), (2, 3), (2, 4), (3, 4),
        (2, 5), (3, 5), (3, 6)]
WHITE = [(5, 0), (6, 0), (5, 1), (6, 1), (4, 2), (5, 2), (4, 3), (5, 3), (4, 4), (4, 5)]

THEMES = {
    "dark": dict(bg0="#0c0e13", bg1="#000000", rim="#ffffff", rim_o=".14", fg="#ffffff",
                 sub="#c9ccd1", dim="#8a8f98", chip="#ffffff", chip_o=".05", chip_line="#ffffff",
                 chip_line_o=".16", blue="#5ea2ff", white="#f5f7fa", grid_o=".045", scan_o=".07",
                 dev="#111319", scr="#05070a", win="#1a1e26"),
    "light": dict(bg0="#ffffff", bg1="#f3f5f8", rim="#1f2328", rim_o=".12", fg="#0b0d12",
                  sub="#2f353d", dim="#5d646d", chip="#1f2328", chip_o=".035", chip_line="#1f2328",
                  chip_line_o=".16", blue="#3f8cf7", white="#14171c", grid_o=".05", scan_o=".08",
                  dev="#e9ecf0", scr="#ffffff", win="#f1f3f6"),
}

W, H = 1280, 420
# Per Features font: the tagline's face, the face of the small line and the chips (a
# monospaced one where the script has it), the text whose ink the chips' text centres
# (None: the chips' own letters), and the small line's size and tracking: a face that
# is not monospaced looks smaller at the same size.
FACES = {
    "geist": ("geist-regular", "geist-mono", "H", 12, 0.04),
    "inter": ("inter-regular", "inter-regular", "H", 12.5, 0.06),
    "devanagari": ("devanagari", "devanagari", None, 13.5, 0),
}
for cjk in ("cjk-jp", "cjk-kr", "cjk-sc", "cjk-tc"):
    FACES[cjk] = (cjk, cjk, None, 13, 0.04)
STOPS = ".。।"  # a tagline's final stop, which the README's alternative text leaves out

# The left column: the V, then the name, the tagline, the caption and the chips.
LOGO = (62, 114)  # x, y of the V's first block
TEXT_X = 344
NAME_Y, TAGLINE_Y, CAPTION_Y = 160, (208, 244), 282
CHIP_Y = 318  # top of the chips' row
# The room of each text from TEXT_X: the tagline and the small line end GAP pixels
# before the tablet and the laptop, beside which they sit; the chips' row at the card's
# right margin. Then each text's size and the smallest it may shrink to.
GAP = 32
TAGLINE_W, CAPTION_W, CHIPS_W = 912 - GAP - TEXT_X, 1006 - GAP - TEXT_X, W - 62 - TEXT_X
TAGLINE_SIZE, CHIP_SIZE = (28, 22), (14, 12)
CAPTION_SHRINK = 1.5  # how much smaller than its size the small line may be drawn
# The devices, above the chips' row: a PC (x, y, width, height) and three others.
PC = (1018, 70, 150, 96)
DEVICES = [("tablet", 912, 96, 78, 104, 10, "2"), ("phone", 1192, 104, 44, 86, 10, "3"),
           ("laptop", 1030, 198, 126, 74, 7, "4")]
LINKS = {"tablet": ((1018, 138), (990, 148)), "phone": ((1168, 138), (1192, 147)),
         "laptop": ((1093, 174), (1093, 198))}


def screen(t, x, y, w, h, r, num, mono, delay, kind):
    """A device: its frame, a screen with a small window, and its monitor number."""
    bez = 5 if kind != "monitor" else 4
    out = [f'<g class="dev" style="animation-delay:{delay:.2f}s">']
    out.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{t["dev"]}" '
               f'stroke="{t["rim"]}" stroke-opacity=".35" stroke-width="1.2"/>')
    sx, sy, sw, sh = x + bez, y + bez, w - 2 * bez, h - 2 * bez
    out.append(f'<rect x="{sx}" y="{sy}" width="{sw}" height="{sh}" rx="{max(r - bez, 2)}" fill="{t["scr"]}"/>')
    ww, wh = sw * .62, sh * .5
    wx, wy = sx + sw * .14, sy + sh * .22
    lines = [.9, .6, .75][:max(1, int((wh - 8) // 5))]
    out.append(f'<g class="on" style="animation-delay:{delay + .35:.2f}s">'
               f'<rect x="{wx:.1f}" y="{wy:.1f}" width="{ww:.1f}" height="{wh:.1f}" rx="2.5" '
               f'fill="{t["win"]}" stroke="{t["rim"]}" stroke-opacity=".25" stroke-width=".8"/>'
               + "".join(f'<rect x="{wx + 5:.1f}" y="{wy + 6 + i * 5:.1f}" width="{(ww - 10) * f:.1f}" '
                         f'height="2" fill="{t["sub"]}" fill-opacity=".7"/>' for i, f in enumerate(lines))
               + "</g>")
    out.append(mono.run(num, sx + sw - 5, sy + sh - 5, 10, t["blue"], anchor="end"))
    if kind == "laptop":
        out.append(f'<rect x="{x - 12}" y="{y + h}" width="{w + 24}" height="6" rx="3" fill="{t["dev"]}" '
                   f'stroke="{t["rim"]}" stroke-opacity=".35" stroke-width="1.2"/>')
    out.append("</g>")
    return "".join(out)


def logo(t):
    """The V: a 7 by 7 grid of rounded blocks, assembled block by block."""
    step, block = 28, 23.5
    ox, oy = LOGO
    order = sorted([(c, r, "b") for c, r in BLUE] + [(c, r, "w") for c, r in WHITE],
                   key=lambda b: (b[1], b[0]))
    return "<g>" + "".join(
        f'<rect class="{"bl" if arm == "b" else "br"}" style="animation-delay:{0.15 + i * 0.045:.3f}s" '
        f'x="{ox + c * step}" y="{oy + r * step}" width="{block}" height="{block}" rx="5" '
        f'fill="{t["blue"] if arm == "b" else t["white"]}"/>'
        for i, (c, r, arm) in enumerate(order)) + "</g>"


class Text:
    """A face for the banner's texts: a font with, where it lacks Latin letters (as
    Devanagari does), Geist's; tracking only where the face is a single font."""

    def __init__(self, main, fallback):
        self.main = main
        self.face = main if main.covers("A") else Mixed(main, fallback)

    def check(self, text):
        """Fails on a character that no face of this one draws."""
        faces = [self.main] + ([self.face.fallback] if isinstance(self.face, Mixed) else [])
        lacking = [c for c in text if c != " " and not any(f.covers(c) for f in faces)]
        if lacking:
            raise SystemExit(f"no glyph for {''.join(lacking)!r} in {text!r}")

    def width(self, text, size, track=0.0):
        if isinstance(self.face, Mixed):
            return self.face.width(text, size)
        return self.face.width(text, size, track)

    def run(self, text, x, y, size, fill, track=0.0):
        self.check(text)
        if isinstance(self.face, Mixed):
            return self.face.run(text, x, y, size, fill)
        return self.face.run(text, x, y, size, fill, track=track)

    def baseline(self, texts, size, middle):
        """The baseline that centres the ink of the main font's letters in `texts`."""
        own = ["".join(c for c in text if self.main.covers(c)) for text in texts]
        return self.main.baseline([text for text in own if text.strip()], size, middle)


class Fonts:
    """The fonts a banner uses, each loaded once, so that its outlines are defined once."""
    KEYS = {"geist": "m", "geist-regular": "r", "geist-mono": "o"}

    def __init__(self):
        self.faces = {}

    def __getitem__(self, name):
        if name not in self.faces:
            self.faces[name] = Face(name, self.KEYS.get(name, f"f{len(self.faces)}"))
        return self.faces[name]

    def text(self, name):
        return Text(self[name], self["geist-regular"])

    def defs(self):
        return "".join(face.defs() for face in self.faces.values())


def fit(width, sizes, room, what):
    """The largest size, from sizes[0] down to sizes[1] by quarter pixels, at which
    `width(size)` fits in `room` pixels."""
    size, floor = sizes
    while width(size) > room:
        size -= 0.25
        if size < floor:
            raise SystemExit(f"{what} does not fit in {room} px even at {floor} px")
    return size


def chips(t, face, labels, ink):
    """The four chips in one row, their text smaller where the row would not fit."""
    def widths(size):
        return [face.width(label, size) + 30 + size for label in labels]
    size = fit(lambda s: sum(widths(s)) + 10 * (len(labels) - 1), CHIP_SIZE, CHIPS_W,
               "the chips " + " / ".join(labels))
    base = face.baseline([ink] if ink else labels, size, CHIP_Y + 18)
    out, x = [], TEXT_X
    for i, (label, w) in enumerate(zip(labels, widths(size))):
        out.append(
            f'<g class="fade chip" style="animation-delay:{1.25 + i * 0.15:.2f}s">'
            f'<rect x="{x:.1f}" y="{CHIP_Y}" width="{w:.1f}" height="36" rx="10" fill="{t["chip"]}" '
            f'fill-opacity="{t["chip_o"]}" stroke="{t["chip_line"]}" stroke-opacity="{t["chip_line_o"]}"/>'
            f'<rect x="{x + 15:.1f}" y="{CHIP_Y + 14}" width="8" height="8" rx="1.5" fill="{t["blue"]}"/>'
            + face.run(label, x + 31, base, size, t["fg"]) + "</g>")
        x += w + 10
    return "".join(out)


def devices(t, mono):
    """Several screens at once: a PC and three devices, each its own monitor."""
    out = []
    for i, (kind, *_rest) in enumerate(DEVICES):
        (x1, y1), (x2, y2) = LINKS[kind]
        delay = 1.9 + i * .3
        out.append(f'<path class="link" style="animation-delay:{delay:.2f}s,{delay:.2f}s" d="M{x1} {y1}L{x2} {y2}" '
                   f'stroke="{t["blue"]}" stroke-width="1.6" stroke-dasharray="2 4" stroke-linecap="round" fill="none"/>')
    x, y, w, h = PC
    cx = x + w / 2
    stand = (f'stroke="{t["rim"]}" stroke-opacity=".35" stroke-width="1.2"')
    out.append(f'<rect class="dev" style="animation-delay:1.5s" x="{cx - 14}" y="{y + h}" width="28" height="10" '
               f'fill="{t["dev"]}" {stand}/>'
               f'<rect class="dev" style="animation-delay:1.5s" x="{cx - 34}" y="{y + h + 9}" width="68" height="4" '
               f'rx="2" fill="{t["dev"]}" {stand}/>')
    out.append(screen(t, *PC, 7, "1", mono, 1.5, "monitor"))
    for i, (kind, x, y, w, h, r, num) in enumerate(DEVICES):
        out.append(screen(t, x, y, w, h, r, num, mono, 1.9 + i * .3, kind))
    return "".join(out)


def label(code):
    """The banner's alternative text, as the README gives it: "Vitral — <tagline>"."""
    first, second = BANNER[code]["tagline"]
    joined = first + second if first[-1] in "，、" else f"{first} {second}"
    return "Vitral — " + joined.rstrip(STOPS)


def banner(code, theme):
    t = THEMES[theme]
    texts, spec = BANNER[code], FEATURES[code]
    tagline_font, small_font, ink, cap_size, tracking = FACES[spec["font"]]
    fonts = Fonts()
    med, mono = fonts["geist"], fonts["geist-mono"]
    tagline, small = fonts.text(tagline_font), fonts.text(small_font)
    items = spec["items"]  # the chips: Features titles, and touch and sound joined
    labels = [items[1][0], items[0][0], texts["touch"], items[6][0]]
    tag_size = fit(lambda s: max(tagline.width(line, s, -0.01) for line in texts["tagline"]),
                   TAGLINE_SIZE, TAGLINE_W, "the tagline")
    cap_size = fit(lambda s: small.width(texts["caption"], s, tracking),
                   (cap_size, cap_size - CAPTION_SHRINK), CAPTION_W, "the small line")
    parts = [logo(t),
             '<g class="fade name" style="animation-delay:.5s">'
             + med.run("VITRAL", TEXT_X - 4, NAME_Y, 96, t["fg"], track=-0.02) + "</g>",
             '<g class="fade tag" style="animation-delay:.75s">'
             + "".join(tagline.run(line, TEXT_X, y, tag_size, t["sub"], -0.01)
                       for line, y in zip(texts["tagline"], TAGLINE_Y))
             + "</g>",
             '<g class="fade cap" style="animation-delay:.95s">'
             + small.run(texts["caption"], TEXT_X, CAPTION_Y, cap_size, t["dim"], tracking) + "</g>",
             chips(t, small, labels, ink), devices(t, mono)]
    css = f"""
.bl,.br{{animation:drop .7s cubic-bezier(.2,.8,.2,1) both}}
.br{{animation-name:dropr}}
@keyframes drop{{from{{opacity:0;transform:translate(-26px,-34px)}}}}
@keyframes dropr{{from{{opacity:0;transform:translate(26px,-34px)}}}}
.fade{{animation:fade .8s ease-out both}}
@keyframes fade{{from{{opacity:0;transform:translateY(8px)}}}}
.dev{{animation:fade .7s ease-out both}}
.on{{animation:on .6s ease-out both}}
@keyframes on{{from{{opacity:0}}}}
.link{{animation:fade .5s ease-out both,flow 1.2s linear infinite}}
@keyframes flow{{to{{stroke-dashoffset:-12}}}}
.scan{{animation:scan 7s linear 1.6s infinite both}}
@keyframes scan{{from{{transform:translateY(-120px)}}to{{transform:translateY({H + 40}px)}}}}
@media (prefers-reduced-motion:reduce){{*{{animation:none!important}}.scan{{display:none}}}}
"""
    ox, oy = LOGO
    grid = (f'<pattern id="px" width="28" height="28" patternUnits="userSpaceOnUse" x="{ox - 2.5}" y="{oy - 2.5}">'
            f'<rect x="0" y="0" width="1.5" height="1.5" fill="{t["rim"]}" fill-opacity="{float(t["grid_o"]) * 4:.2f}"/></pattern>')
    defs = fonts.defs()
    name = label(code)
    return f"""{HEADER}<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="{name}">
<title>{name}</title>
<style>{css}</style>
<defs>
<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{t["bg0"]}"/><stop offset="1" stop-color="{t["bg1"]}"/></linearGradient>
<linearGradient id="sc" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{t["blue"]}" stop-opacity="0"/><stop offset=".85" stop-color="{t["blue"]}" stop-opacity="{t["scan_o"]}"/><stop offset="1" stop-color="{t["blue"]}" stop-opacity="0"/></linearGradient>
<clipPath id="card"><rect x="1" y="1" width="{W - 2}" height="{H - 2}" rx="28"/></clipPath>
{grid}
{defs}
</defs>
<rect x="1" y="1" width="{W - 2}" height="{H - 2}" rx="28" fill="url(#bg)"/>
<g clip-path="url(#card)">
<rect x="0" y="0" width="{W}" height="{H}" fill="url(#px)"/>
<rect x="296" y="0" width="1" height="{H}" fill="{t["rim"]}" fill-opacity="{t["grid_o"]}"/>
<rect class="scan" x="0" y="0" width="{W}" height="90" fill="url(#sc)" transform="translate(0 -120)"/>
</g>
{"".join(parts)}
<rect x="1" y="1" width="{W - 2}" height="{H - 2}" rx="28" fill="none" stroke="{t["rim"]}" stroke-opacity="{t["rim_o"]}" stroke-width="1.5"/>
</svg>
"""


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "docs/assets/readme"
    codes = sys.argv[2:] or list(BANNER)
    out.mkdir(parents=True, exist_ok=True)
    for code in codes:
        for theme in THEMES:
            path = out / (f"banner-{theme}.svg" if code == "en" else f"banner-{code}-{theme}.svg")
            path.write_text(banner(code, theme), encoding="utf-8")
            print("wrote", path, f"{path.stat().st_size // 1024} KiB")


if __name__ == "__main__":
    main()
