// SPDX-License-Identifier: CC-BY-4.0
/*
 * The guide's step illustrations, 240 by 150, in pencil: each draws itself
 * in about three seconds once it is in view (StepArt.astro). They carry no
 * words, only names that stay the same in every language.
 */
import { Sketch, monoWidth } from '../../../data/raspberry/sketch';
import type { ArtKind } from '../../../data/raspberry/guide';
import { board, card, check, laptop, phone, qr, screenOn, tv, desktop } from './parts';

type Pt = [number, number];
const row = (n: number, r = 0): [number, number][] => Array.from({ length: n }, (_, i) => [i, r]);

function flash(s: Sketch) {
  let m = s.mark();
  card(s, 26, 30, 1.5);
  s.fit(m, 0.1, 1.1);
  s.text(51.5, 120, 'microSD', 1.0, { anchor: 'middle', size: 10 });
  m = s.mark();
  s.curve([[86, 62], [114, 50], [146, 62]], { c: 'd' });
  s.poly([[139, 55], [147, 62], [138, 67]], { c: 'd' });
  s.fit(m, 1.1, 1.6);
  m = s.mark();
  s.rrect(160, 26, 100, 96, 6);
  s.rect(152, 54, 12, 20, { c: 'w' });
  s.hatch(165, 122, 80, 5, 3.2);
  s.rect(190, 52, 26, 26);
  s.hatch(190, 52, 26, 26, 3.4);
  s.fit(m, 1.2, 2.1);
  s.blocks(90, 98, 6, row(8), 1.9, 0.11, 'blk', 7.6);
  s.at(2.9);
  check(s, 158, 132, 0.9);
}

function plug(s: Sketch) {
  let m = s.mark();
  const b = board(s, 10, 46, 0.7);
  s.fit(m, 0.1, 1.2);
  m = s.mark();
  const scr = tv(s, 150, 8, 84, 58);
  s.fit(m, 0.8, 1.6);
  m = s.mark();
  s.rect(b.hdmi[0] - 4, b.hdmi[1] - 1, 8, 7, { c: 'w' });
  s.curve([[b.hdmi[0], b.hdmi[1] + 6], [b.hdmi[0] + 4, 140], [120, 146], [222, 134], [230, 96], [218, 70]], { dur: 0.7 });
  const hdmi = s.last(1);
  s.rect(213, 66, 10, 7, { c: 'w' });
  s.fit(m, 1.6, 2.4);
  s.text(150, 138, 'HDMI', 2.2, { anchor: 'middle', size: 9 });
  m = s.mark();
  s.rect(b.power[0] - 4, b.power[1] - 1, 8, 7, { c: 'w' });
  s.curve([[b.power[0], b.power[1] + 6], [b.power[0] - 2, 140], [8, 148], [-8, 150]], { dur: 0.4 });
  s.poly([[12, 118], [6, 128], [13, 128], [7, 138]], { c: 'w' });
  s.fit(m, 2.3, 2.8);
  s.flow(hdmi, 3.0);
  screenOn(s, scr.x, scr.y, scr.w, scr.h, 2.9, 5);
}

function terminal(s: Sketch, lines: number) {
  let m = s.mark();
  s.rrect(18, 16, 204, 118, 6);
  s.line(18, 32, 222, 32, { c: 'd' });
  for (const x of [30, 40, 50]) s.ellipse(x, 24, 2.4, 2.4, { c: 'd', dur: 0.08 });
  s.hatch(22, 134, 204, 5, 3.4);
  s.fit(m, 0.1, 1.0);
  const lens = [128, 92, 146, 70];
  let t = 1.1;
  for (let i = 0; i < lines; i++) {
    const y = 52 + i * 20;
    s.text(32, y + 4, '$', t, { cls: 'code', size: 12 });
    m = s.mark();
    s.line(46, y, 46 + lens[i % 4], y, { c: i === lines - 1 ? 'w' : 'd', dur: 0.5 });
    s.fit(m, t + 0.1, t + 0.7);
    t += 0.75;
  }
  s.caret(52 + lens[(lines - 1) % 4], 52 + (lines - 1) * 20 - 6, 6, 11, t);
}

/** The sender's address on its laptop, in a capsule sized from the address:
 *  the capsule, the window around it and the laptop grow with the text, so the
 *  address never runs past the capsule's ends. */
function address(s: Sketch) {
  const ip = '192.168.1.10:7421';
  const size = 10;
  const tw = monoWidth(ip, size);
  // Capsule: the text plus 11 on each side; window: 8 around the capsule; screen: 10 around the window.
  const pw = tw + 22;
  const ww = pw + 16;
  const lw = ww + 32;
  const lx = 120 - lw / 2;
  let m = s.mark();
  const scr = laptop(s, lx, 18, lw, 96);
  s.fit(m, 0.1, 1.2);
  s.glow(scr.x, scr.y, scr.w, scr.h, 1.2);
  m = s.mark();
  s.rect(scr.x + 10, scr.y + 10, ww, scr.h - 20, { c: 'w' });
  s.line(scr.x + 10, scr.y + 22, scr.x + 10 + ww, scr.y + 22, { c: 'd' });
  s.fit(m, 1.3, 1.9);
  s.blocks(scr.x + 15, scr.y + 13.5, 4, row(3), 1.8, 0.06, 'blk w', 5.5);
  m = s.mark();
  s.rrect(120 - pw / 2, scr.y + 33, pw, 22, 11);
  s.fit(m, 1.9, 2.3);
  s.text(120, scr.y + 47.5, ip, 2.3, { anchor: 'middle', size, cls: 'code', w: tw });
  m = s.mark();
  const ex = lx + lw + 4;
  for (const r of [10, 17]) s.curve([[ex + r * 0.5, 60 - r], [ex + r, 66], [ex + r * 0.5, 72 + r]], { c: 'd' });
  s.fit(m, 2.6, 3.0);
}

function boot(s: Sketch) {
  let m = s.mark();
  const scr = tv(s, 30, 10, 180, 110);
  s.fit(m, 0.1, 1.3);
  screenOn(s, scr.x, scr.y, scr.w, scr.h, 1.4, 7);
  m = s.mark();
  const { x, y, w, h } = scr;
  const L = (a: Pt, b: Pt, c: Pt) => s.poly([a, b, c], { c: 'w', dur: 0.15 });
  L([x + 4, y + 14], [x + 4, y + 4], [x + 14, y + 4]);
  L([x + w - 14, y + 4], [x + w - 4, y + 4], [x + w - 4, y + 14]);
  L([x + w - 4, y + h - 14], [x + w - 4, y + h - 4], [x + w - 14, y + h - 4]);
  L([x + 14, y + h - 4], [x + 4, y + h - 4], [x + 4, y + h - 14]);
  s.fit(m, 2.2, 2.8);
}

function pair(s: Sketch, onPhone: boolean) {
  const digits = ['4', '8', '2', '9', '1', '3'];
  let m = s.mark();
  let boxes: Pt[];
  if (onPhone) {
    const scr = phone(s, 18, 8, 70, 134);
    boxes = digits.map((_, i) => [scr.x + 6 + (i % 3) * 18, scr.y + 30 + Math.floor(i / 3) * 26]);
  } else {
    const scr = tv(s, 6, 16, 124, 80);
    boxes = digits.map((_, i) => [scr.x + 8 + i * 17, scr.y + 22]);
  }
  s.fit(m, 0.1, 1.1);
  m = s.mark();
  for (const [bx, by] of boxes) s.rect(bx, by, 14, 18, { c: 'd', dur: 0.08 });
  s.fit(m, 1.1, 1.6);
  digits.forEach((d, i) => s.text(boxes[i][0] + 7, boxes[i][1] + 13.5, d, 1.6 + i * 0.08, { anchor: 'middle', size: 12, cls: 'big' }));
  m = s.mark();
  s.curve([[onPhone ? 104 : 136, 74], [146, 64], [158, 74]], { c: 'd' });
  s.poly([[151, 68], [158, 74], [150, 79]], { c: 'd' });
  s.fit(m, 2.0, 2.4);
  m = s.mark();
  let tx: number;
  let ty: number;
  if (onPhone) {
    s.rrect(166, 40, 66, 56, 5);
    s.line(166, 52, 232, 52, { c: 'd' });
    tx = 172;
    ty = 74;
    s.text(172, 66, '$', 2.4, { cls: 'code', size: 10 });
  } else {
    const scr = laptop(s, 170, 40, 60, 42);
    tx = scr.x + 4;
    ty = scr.y + 22;
  }
  s.fit(m, 2.2, 2.9);
  digits.forEach((d, i) => s.text(tx + i * 7.5, ty, d, 2.9 + i * 0.16, { size: 10.5, cls: 'code' }));
  s.at(4.0);
  check(s, 190, 116, 1.1);
}

function desk(s: Sketch) {
  let m = s.mark();
  const scr = tv(s, 30, 8, 180, 110);
  s.fit(m, 0.1, 1.3);
  s.glow(scr.x, scr.y, scr.w, scr.h, 1.3);
  m = s.mark();
  desktop(s, scr.x, scr.y, scr.w, scr.h, false);
  s.fit(m, 1.4, 2.6);
  s.text(120, 147, 'labwc', 2.4, { anchor: 'middle', size: 10, cls: 'code' });
}

function build(s: Sketch, web: boolean) {
  const at: Pt[] = [[34, 70], [74, 70], [114, 70], [54, 36], [94, 36], [74, 4]];
  for (const [i, [x, y]] of at.entries()) {
    const m = s.mark();
    s.rect(x, y + 10, 34, 28);
    s.poly([[x, y + 10], [x + 8, y + 2], [x + 42, y + 2], [x + 34, y + 10]], { c: 'd' });
    s.poly([[x + 42, y + 2], [x + 42, y + 30], [x + 34, y + 38]], { c: 'd' });
    s.hatch(x, y + 10, 34, 28, i % 2 ? 4.5 : 3.4);
    s.fit(m, 0.1 + i * 0.35, 0.6 + i * 0.35);
  }
  s.text(176, 70, web ? 'wasm' : 'aarch64', 2.2, { anchor: 'middle', size: 10, cls: 'code' });
  s.blocks(150, 86, 5, row(8), 2.3, 0.09, 'blk', 6.8);
  s.at(3.2);
  check(s, 168, 104, 1.1);
}

function scan(s: Sketch) {
  let m = s.mark();
  const scr = laptop(s, 18, 30, 112, 74);
  s.fit(m, 0.1, 1.1);
  qr(s, scr.x + 26, scr.y + 6, 3.6, 1.2);
  m = s.mark();
  const ps = phone(s, 160, 8, 64, 134);
  s.fit(m, 1.0, 2.0);
  s.glow(ps.x, ps.y, ps.w, ps.h, 2.0, 3);
  qr(s, ps.x + 9, ps.y + 30, 2.6, 2.2);
  m = s.mark();
  const fx = ps.x + 4;
  const fy = ps.y + 25;
  const f = 46;
  const L = (a: Pt, b: Pt, c: Pt) => s.poly([a, b, c], { c: 'w', dur: 0.12 });
  L([fx, fy + 8], [fx, fy], [fx + 8, fy]);
  L([fx + f - 8, fy], [fx + f, fy], [fx + f, fy + 8]);
  L([fx + f, fy + f - 8], [fx + f, fy + f], [fx + f - 8, fy + f]);
  L([fx + 8, fy + f], [fx, fy + f], [fx, fy + f - 8]);
  s.fit(m, 2.1, 2.6);
  s.scan(fx + 2, fy + 2, f - 4, f - 4, 2.6);
  s.at(3.4);
  check(s, ps.x + 20, ps.y + 84, 0.9);
}

/** Draws the illustration of a kind; `n` varies it (lines of a terminal,
 *  the phone's side of a pairing, the web receiver's build). */
export function art(kind: ArtKind, seed: number, n = 1): Sketch {
  const s = new Sketch(seed);
  switch (kind) {
    case 'flash': flash(s); break;
    case 'plug': plug(s); break;
    case 'terminal': terminal(s, Math.min(4, Math.max(1, n))); break;
    case 'address': address(s); break;
    case 'boot': boot(s); break;
    case 'pair': pair(s, n === 2); break;
    case 'desktop': desk(s); break;
    case 'build': build(s, n === 2); break;
    case 'qr': scan(s); break;
  }
  return s;
}
