#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Draws the README's support button, "Buy us a coffee", once per language, into
docs/assets/readme/coffee.svg and coffee-<lang>.svg.

Its text is drawn as paths (outline.py), so it looks the same everywhere. The button is
dark and shows on light and dark pages alike, like the badges. To change a text, edit
LANGS below and run the script again.

Needs: pip install fonttools uharfbuzz; the Geist fonts in crates/vitral-app; and, from
the system (Debian: fonts-inter fonts-noto-cjk fonts-noto-core), Inter for Vietnamese,
Noto Sans CJK for Chinese, Japanese and Korean, Noto Sans Devanagari for Hindi. The
fonts used are named in THIRD_PARTY_NOTICES.md.

Usage: scripts/readme-assets/generate.py [output directory]
"""
import sys
from pathlib import Path

from outline import ROOT, Face

# Code, font, support button.
LANGS = [
    ("en", "geist", "Buy us a coffee"),
    ("es", "geist", "Invítanos un café"),
    ("pt", "geist", "Pague um café pra gente"),
    ("fr", "geist", "Offrez-nous un café"),
    ("de", "geist", "Spendier uns einen Kaffee"),
    ("it", "geist", "Offrici un caffè"),
    ("nl", "geist", "Trakteer ons op koffie"),
    ("pl", "geist", "Postaw nam kawę"),
    ("ru", "geist", "Угостите нас кофе"),
    ("uk", "geist", "Пригостіть нас кавою"),
    ("tr", "geist", "Bize bir kahve ısmarlayın"),
    ("zh", "cjk-sc", "请我们喝杯咖啡"),
    ("zh-TW", "cjk-tc", "請我們喝杯咖啡"),
    ("ja", "cjk-jp", "コーヒーをおごる"),
    ("ko", "cjk-kr", "커피 한 잔 사 주기"),
    ("id", "geist", "Traktir kami kopi"),
    ("vi", "inter", "Mời chúng tôi một ly cà phê"),
    ("hi", "devanagari", "हमें एक कॉफ़ी पिलाएँ"),
]

# Each font's size, where Geist is 19 px, and the stroke (font units) that makes a
# regular face as heavy as Geist Medium. The baseline is not set: the text's ink is
# centred in the capsule (Face.baseline), as is the cup.
METRICS = {
    "geist": (19, 0),
    "inter": (19, 0),
    "devanagari": (18.5, 22),
}
for cjk in ("cjk-jp", "cjk-kr", "cjk-sc", "cjk-tc"):
    METRICS[cjk] = (17.5, 22)

BLUE, WHITE, FILL = "#5ea2ff", "#ffffff", "#0b0d12"
HEADER = "<!-- SPDX-License-Identifier: CC-BY-4.0 -->\n"

# A cup of coffee, with steam in blue: rows of columns on a grid.
CUP = [
    ([1, 3, 5], BLUE), ([2, 4], BLUE), ([], WHITE),
    ([0, 1, 2, 3, 4, 5], WHITE), ([0, 1, 2, 3, 4, 5, 6], WHITE),
    ([0, 1, 2, 3, 4, 6], WHITE), ([0, 1, 2, 3, 4, 5], WHITE), ([1, 2, 3, 4], WHITE),
]


def pixels(rows, x0, middle, step, cell):
    """Square pixels in rows of columns, the rows centred on the line `middle`."""
    y0 = middle - ((len(rows) - 1) * step + cell) / 2
    out = []
    for r, (cols, fill) in enumerate(rows):
        for c in cols:
            out.append(f'<rect x="{x0 + c * step:.1f}" y="{y0 + r * step:.1f}" '
                       f'width="{cell:g}" height="{cell:g}" fill="{fill}"/>')
    return '<g shape-rendering="crispEdges">' + "".join(out) + "</g>"


def coffee(font, text):
    """The support button: 52 px high, the cup, then the text in white."""
    face = Face(font)
    size, stroke = METRICS[font]
    width = 62 + face.width(text, size) + 24
    base = face.baseline([text], size, 26, stroke)
    body = (f'<rect x=".75" y=".75" width="{width - 1.5:.1f}" height="50.5" rx="14" '
            f'fill="{FILL}" stroke="#ffffff" stroke-opacity=".22" stroke-width="1.5"/>'
            + pixels(CUP, 20.0, 26, 3.6, 3)
            + face.run(text, 62, base, size, WHITE, stroke))
    return (f'{HEADER}<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0f}" '
            f'height="52" viewBox="0 0 {width:.1f} 52" role="img" '
            f'aria-label="{text}"><title>{text}</title><defs>{face.defs()}</defs>'
            f"{body}</svg>\n")


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "docs/assets/readme"
    out.mkdir(parents=True, exist_ok=True)
    for code, font, text in LANGS:
        name = "coffee.svg" if code == "en" else f"coffee-{code}.svg"
        (out / name).write_text(coffee(font, text), encoding="utf-8")
    print(f"{len(LANGS)} buttons written to {out}")


if __name__ == "__main__":
    main()
