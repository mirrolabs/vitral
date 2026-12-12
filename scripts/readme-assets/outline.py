# SPDX-License-Identifier: AGPL-3.0-only
"""Text as SVG paths: shaped with HarfBuzz, outlines taken from the font with fontTools.

The pictures then look the same in every browser and need no font file.
"""
from pathlib import Path

import uharfbuzz as hb
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent.parent
GEIST = ROOT / "crates/vitral-app/assets/fonts"
SYSTEM = Path("/usr/share/fonts")

# Where each font comes from: the repository (Geist) or the system's packages
# (Debian: fonts-inter, fonts-noto-cjk, fonts-noto-core). Font number, for a collection.
FONTS = {
    "geist": (GEIST / "Geist-Medium.ttf", 0),
    "geist-regular": (GEIST / "Geist-Regular.ttf", 0),
    "geist-mono": (GEIST / "GeistMono-Regular.ttf", 0),
    "inter": (SYSTEM / "opentype/inter/Inter-Medium.otf", 0),
    "inter-regular": (SYSTEM / "opentype/inter/Inter-Regular.otf", 0),
    "cjk-jp": (SYSTEM / "opentype/noto/NotoSansCJK-Regular.ttc", 0),
    "cjk-kr": (SYSTEM / "opentype/noto/NotoSansCJK-Regular.ttc", 1),
    "cjk-sc": (SYSTEM / "opentype/noto/NotoSansCJK-Regular.ttc", 2),
    "cjk-tc": (SYSTEM / "opentype/noto/NotoSansCJK-Regular.ttc", 3),
    "devanagari": (SYSTEM / "truetype/noto/NotoSansDevanagari-Regular.ttf", 0),
}


class Face:
    """One font: shapes runs of text and collects the outlines they use, each
    under `<key><glyph number in hex>`."""

    def __init__(self, name, key="g"):
        path, number = FONTS[name]
        self.font = TTFont(path, fontNumber=number)
        self.glyphs = self.font.getGlyphSet()
        self.cmap = self.font.getBestCmap()
        self.upm = self.font["head"].unitsPerEm
        self.hb = hb.Font(hb.Face(hb.Blob.from_file_path(str(path)), number))
        self.key = key
        self.used = {}

    def covers(self, char):
        return ord(char) in self.cmap

    def shape(self, text, track=0.0):
        """Glyph numbers with their pen positions (x, y) and the run's advance,
        in font units; `track` adds that fraction of the em after each glyph."""
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(self.hb, buf, {})
        out, pen = [], 0
        for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
            out.append((info.codepoint, pen + pos.x_offset, pos.y_offset))
            pen += pos.x_advance + round(track * self.upm)
        return out, pen

    def width(self, text, size, track=0.0):
        return self.shape(text, track)[1] * size / self.upm

    def ink(self, text, stroke=0):
        """The lowest and highest points the outlines of `text` reach, above the
        baseline, in font units, a stroke included: what the eye sees, not the
        font's line box."""
        low, high = None, None
        for gid, _, gy in self.shape(text)[0]:
            pen = BoundsPen(self.glyphs)
            self.glyphs[self.font.getGlyphName(gid)].draw(pen)
            if pen.bounds is None:
                continue  # a space
            _, y_min, _, y_max = pen.bounds
            low = y_min + gy if low is None else min(low, y_min + gy)
            high = y_max + gy if high is None else max(high, y_max + gy)
        return low - stroke / 2, high + stroke / 2

    def baseline(self, texts, size, middle, stroke=0):
        """The baseline that centres the ink of `texts`, drawn at `size` pixels to
        the em, on the line `middle` pixels from the top."""
        inks = [self.ink(t, stroke) for t in texts]
        low, high = min(i[0] for i in inks), max(i[1] for i in inks)
        return middle + (low + high) / 2 * size / self.upm

    def _id(self, gid):
        key = f"{self.key}{gid:x}"
        if key not in self.used:
            pen = SVGPathPen(self.glyphs)
            self.glyphs[self.font.getGlyphName(gid)].draw(TransformPen(pen, (1, 0, 0, -1, 0, 0)))
            self.used[key] = pen.getCommands()
        return key

    def run(self, text, x, y, size, fill, stroke=0, track=0.0, anchor="start"):
        """`text` with its baseline's start (or, with `anchor` "end", its end) at
        (x, y), `size` pixels to the em, `track` of the em between glyphs. A stroke,
        in font units, makes a regular face as heavy as a medium one."""
        glyphs, advance = self.shape(text, track)
        if anchor == "end":
            x -= advance * size / self.upm
        uses = []
        for gid, gx, gy in glyphs:
            key = self._id(gid)
            if not self.used[key]:
                continue  # a space: nothing to draw
            dy = f' y="{-gy}"' if gy else ""
            uses.append(f'<use href="#{key}" x="{gx}"{dy}/>')
        heavy = (f' stroke="{fill}" stroke-width="{stroke}" stroke-linejoin="round"'
                 if stroke else "")
        return (f'<g transform="translate({x:.1f} {y:.1f}) scale({size / self.upm:.5f})" '
                f'fill="{fill}"{heavy}>' + "".join(uses) + "</g>")

    def defs(self):
        return "".join(f'<path id="{k}" d="{d}"/>' for k, d in self.used.items() if d)


class Mixed:
    """Text in a main face, with the characters it lacks (such as Latin letters in a
    Devanagari font) in a fallback face. The stroke that thickens a regular face
    applies to the main face only."""

    def __init__(self, main, fallback):
        self.main, self.fallback = main, fallback

    def runs(self, text):
        """`text` cut where the face that draws it changes."""
        out = []
        for char in text:
            face = self.main if char == " " or self.main.covers(char) else self.fallback
            if out and out[-1][0] is face:
                out[-1][1] += char
            else:
                out.append([face, char])
        return out

    def width(self, text, size):
        return sum(face.width(part, size) for face, part in self.runs(text))

    def run(self, text, x, y, size, fill, stroke=0):
        out = []
        for face, part in self.runs(text):
            out.append(face.run(part, x, y, size, fill, stroke if face is self.main else 0))
            x += face.width(part, size)
        return "".join(out)

    def defs(self):
        return self.main.defs() + self.fallback.defs()
