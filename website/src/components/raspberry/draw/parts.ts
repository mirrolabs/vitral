// SPDX-License-Identifier: CC-BY-4.0
/*
 * The things the guide draws, in pencil (data/raspberry/sketch.ts): a generic
 * single-board computer (no maker's logo or artwork: a board with a GPIO
 * header, a processor, memory, USB, network, HDMI and USB-C power, labelled
 * by what each part is), a TV, a phone, a laptop, a microSD card and a QR
 * code. Each takes the sketch, where to put it and how large, and returns the
 * points other drawings connect to.
 */
import type { Sketch } from '../../../data/raspberry/sketch';

type Pt = [number, number];

/** The board, 170 by 112 at k = 1 (ports overhang to 176 by 116). */
export function board(s: Sketch, x: number, y: number, k: number) {
  s.place(x, y, k);
  s.rrect(0, 0, 170, 112, 6, { dur: 0.9 });
  // Depth: hatching along the board's lower and right edges.
  s.hatch(5, 112, 166, 5, 4);
  s.hatch(170, 6, 5, 110, 4);
  for (const [hx, hy] of [[7, 7], [123, 7], [7, 105], [123, 105]] as Pt[]) s.ellipse(hx, hy, 3, 3, { c: 'd', dur: 0.1 });
  // GPIO header: two rows of twenty pins.
  s.rect(16, 2, 102, 12, { dur: 0.3 });
  const pins: Pt[] = [];
  for (let i = 0; i < 20; i++) pins.push([19.5 + i * 5, 5.5], [19.5 + i * 5, 10.5]);
  s.dots(pins, { c: 'w', dur: 0.5 });
  // Processor and memory.
  s.rect(46, 38, 32, 32);
  s.rect(51, 43, 22, 22, { c: 'd' });
  s.hatch(46, 38, 32, 32, 3.4);
  s.rect(86, 40, 22, 28);
  s.hatch(86, 40, 22, 28, 4.5);
  // Wireless module and its antenna.
  s.rect(12, 32, 24, 20);
  s.poly([[15, 47], [19, 38], [23, 47], [27, 38], [31, 47]], { c: 'd' });
  // USB and network on the right edge.
  s.rect(140, 26, 36, 24);
  s.line(146, 34, 172, 34, { c: 'd' });
  s.line(146, 42, 172, 42, { c: 'd' });
  s.rect(140, 54, 36, 24);
  s.line(146, 62, 172, 62, { c: 'd' });
  s.line(146, 70, 172, 70, { c: 'd' });
  s.rect(140, 82, 36, 26);
  s.rect(150, 88, 18, 14, { c: 'd' });
  s.hatch(140, 82, 8, 26, 3);
  // Power (USB-C) and two HDMI ports on the lower edge.
  s.rrect(12, 103, 16, 10, 4);
  s.rect(36, 103, 15, 10);
  s.rect(58, 103, 15, 10);
  // microSD slot under the left edge.
  s.rect(-6, 46, 10, 20, { c: 'd' });
  // Traces.
  s.poly([[62, 70], [62, 90], [43.5, 90], [43.5, 103]], { c: 'd' });
  s.poly([[78, 54], [86, 54]], { c: 'd' });
  s.poly([[78, 46], [100, 30], [140, 30]], { c: 'd' });
  s.poly([[36, 42], [46, 42]], { c: 'd' });
  s.place(0, 0, 1);
  const P = (a: number, b: number): Pt => [x + a * k, y + b * k];
  return { hdmi: P(43.5, 113), hdmi2: P(65.5, 113), power: P(20, 113), wlan: P(24, 32), sd: P(-6, 56) };
}

/** The board's labels and its status light, shown from `t`. */
export function boardMarks(s: Sketch, x: number, y: number, k: number, t: number) {
  s.place(x, y, k);
  s.led(8, 88, t, 1.8);
  s.text(67, 25, 'GPIO', t, { size: 7, anchor: 'middle' });
  s.text(62, 81, 'SoC', t, { size: 6.5, anchor: 'middle', cls: 'lbl dim' });
  s.text(97, 77, 'RAM', t, { size: 6.5, anchor: 'middle', cls: 'lbl dim' });
  s.text(124, 46, 'USB', t, { size: 6.5, anchor: 'middle', cls: 'lbl dim' });
  s.text(124, 99, 'LAN', t, { size: 6.5, anchor: 'middle', cls: 'lbl dim' });
  s.text(20, 128, 'USB-C', t, { size: 7, anchor: 'middle' });
  s.text(58, 128, 'HDMI', t, { size: 7 });
  s.text(-10, 58, 'microSD', t, { size: 7, anchor: 'end' });
  s.place(0, 0, 1);
}

/** A lit screen filled with pixel blocks, in a scattered order: a bar and
 *  two windows, one of them playing video (blue). */
export function screenOn(s: Sketch, x: number, y: number, w: number, h: number, t: number, pitch = 6) {
  s.place(0, 0, 1);
  s.glow(x, y, w, h, t);
  const cols = Math.floor((w - 2) / pitch);
  const rows = Math.floor((h - 2) / pitch);
  const white: [number, number][] = [];
  const blue: [number, number][] = [];
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const bar = r === 0 && c < 3;
      const a = r >= 2 && r < rows - 1 && c >= 1 && c < Math.ceil(cols * 0.48) && (r === 2 || c === 1 || (r % 2 === 0 && c < cols * 0.4));
      const v = r >= 3 && r < rows - 1 && c >= Math.ceil(cols * 0.55) && c < cols - 1;
      if (bar || a) white.push([c, r]);
      else if (v) blue.push([c, r]);
    }
  }
  const mix = (cells: [number, number][]) => cells.map((c, i) => ({ c, k: (i * 7919) % 101 })).sort((p, q) => p.k - q.k).map((p) => p.c);
  const dt = 0.6 / Math.max(1, white.length + blue.length);
  s.blocks(x + 1.5, y + 1.5, pitch - 1.5, mix(white), t + 0.2, dt, 'blk w', pitch);
  s.blocks(x + 1.5, y + 1.5, pitch - 1.5, mix(blue), t + 0.3, dt, 'blk', pitch);
}

/** A TV or monitor, with its stand; returns its screen. */
export function tv(s: Sketch, x: number, y: number, w: number, h: number) {
  s.place(0, 0, 1);
  s.rrect(x, y, w, h, 7);
  s.rect(x + 9, y + 9, w - 18, h - 22, { c: 'd' });
  const cx = x + w / 2;
  s.poly([[cx - 16, y + h], [cx - 24, y + h + 18]]);
  s.poly([[cx + 16, y + h], [cx + 24, y + h + 18]]);
  s.line(cx - 52, y + h + 18, cx + 52, y + h + 18);
  s.hatch(cx - 50, y + h + 19, 100, 5, 3.5);
  s.hatch(x + 4, y + h - 10, w - 8, 6, 6);
  return { x: x + 9, y: y + 9, w: w - 18, h: h - 22, bottom: [cx, y + h] as Pt };
}

/** A desktop on a lit screen: a bar, a text window, a video window, a pointer. */
export function desktop(s: Sketch, x: number, y: number, w: number, h: number, video = true) {
  s.place(0, 0, 1);
  s.line(x + 3, y + 8, x + w - 3, y + 8, { c: 'd' });
  s.blocks(x + 4, y + 2.5, 3.5, [[0, 0], [1, 0], [2, 0]], s.t, 0.05, 'blk w');
  const ww = w * 0.46;
  s.rect(x + 8, y + 16, ww, h * 0.62, { c: 'w' });
  for (let i = 0; i < 5; i++) s.line(x + 14, y + 28 + i * 8, x + 14 + ww * (0.5 + ((i * 37) % 40) / 100), y + 28 + i * 8, { c: 'd', dur: 0.12 });
  if (video) {
    const vx = x + w * 0.52;
    s.rect(vx, y + 22, w * 0.42, h * 0.5);
    s.hatch(vx, y + 22, w * 0.42, h * 0.5, 4);
  }
  s.poly([[x + w * 0.7, y + h * 0.66], [x + w * 0.7, y + h * 0.66 + 13], [x + w * 0.7 + 4, y + h * 0.66 + 9], [x + w * 0.7 + 10, y + h * 0.66 + 9], [x + w * 0.7, y + h * 0.66]], { c: 'w', dur: 0.2 });
}

/** A phone, upright; returns its screen. */
export function phone(s: Sketch, x: number, y: number, w: number, h: number) {
  s.place(0, 0, 1);
  s.rrect(x, y, w, h, 12);
  s.rrect(x + 5, y + 14, w - 10, h - 26, 4, { c: 'd' });
  s.ellipse(x + w / 2, y + 7.5, 2, 2, { c: 'd', dur: 0.1 });
  s.line(x + w / 2 - 10, y + h - 6, x + w / 2 + 10, y + h - 6, { c: 'd' });
  s.line(x + w + 1.5, y + 30, x + w + 1.5, y + 48);
  s.hatch(x + w, y + 14, 4, h - 28, 3.5);
  return { x: x + 5, y: y + 14, w: w - 10, h: h - 26 };
}

/** The Pi's desktop on a small screen: a panel, a terminal and a window. */
export function piDesktop(s: Sketch, x: number, y: number, w: number, h: number) {
  s.place(0, 0, 1);
  s.line(x + 2, y + 7, x + w - 2, y + 7, { c: 'd' });
  s.blocks(x + 3, y + 2, 3, [[0, 0], [2, 0], [3, 0]], s.t, 0.05, 'blk w');
  s.rect(x + 5, y + 14, w - 10, h * 0.34, { c: 'w' });
  for (let i = 0; i < 3; i++) s.line(x + 10, y + 23 + i * 7, x + 10 + (w - 22) * (0.8 - i * 0.2), y + 23 + i * 7, { c: 'd', dur: 0.1 });
  s.rect(x + 5, y + h * 0.5, w - 10, h * 0.4);
  s.hatch(x + 5, y + h * 0.5, w - 10, h * 0.4, 4);
}

/** A laptop, open; returns its screen. */
export function laptop(s: Sketch, x: number, y: number, w: number, h: number) {
  s.place(0, 0, 1);
  s.rrect(x, y, w, h, 5);
  s.rect(x + 6, y + 6, w - 12, h - 12, { c: 'd' });
  s.poly([[x - 12, y + h + 14], [x, y + h], [x + w, y + h], [x + w + 12, y + h + 14], [x - 12, y + h + 14]]);
  s.hatch(x - 8, y + h + 3, w + 16, 9, 4);
  return { x: x + 6, y: y + 6, w: w - 12, h: h - 12 };
}

/** A microSD card, 34 by 46 at k = 1, with its contacts. */
export function card(s: Sketch, x: number, y: number, k: number) {
  s.place(x, y, k);
  s.poly([[0, 0], [26, 0], [26, 8], [34, 12], [34, 46], [0, 46], [0, 0]]);
  for (let i = 0; i < 6; i++) s.line(4 + i * 3.6, 3, 4 + i * 3.6, 11, { c: 'w', dur: 0.06 });
  s.hatch(0, 30, 34, 16, 3.5);
  s.place(0, 0, 1);
}

/** A QR code drawn as pixel blocks: three finder squares and modules. */
export function qr(s: Sketch, x: number, y: number, cell: number, t: number) {
  const n = 13;
  const cells: [number, number][] = [];
  const finder = (cx: number, cy: number) => cx < 4 && cy < 4;
  for (let r = 0; r < n; r++) {
    for (let c = 0; c < n; c++) {
      const inFinder = finder(c, r) || finder(n - 1 - c, r) || finder(c, n - 1 - r);
      if (inFinder) continue;
      if (((c * 73856093) ^ (r * 19349663) ^ (c * r * 83492791)) % 7 < 3) cells.push([c, r]);
    }
  }
  s.place(0, 0, 1);
  for (const [fx, fy] of [[0, 0], [n - 3, 0], [0, n - 3]]) {
    s.rect(x + fx * cell, y + fy * cell, cell * 3, cell * 3, { c: 'w', dur: 0.15 });
    s.blocks(x + (fx + 1) * cell + 0.5, y + (fy + 1) * cell + 0.5, cell - 1, [[0, 0]], t, 0, 'blk w', cell);
  }
  s.blocks(x + 0.5, y + 0.5, cell - 1, cells, t, 0.012, 'blk', cell);
}

/** A check mark, in white. */
export function check(s: Sketch, x: number, y: number, k = 1) {
  s.place(x, y, k);
  s.poly([[0, 6], [5, 11], [14, 0]], { c: 'w', dur: 0.3 });
  s.place(0, 0, 1);
}
