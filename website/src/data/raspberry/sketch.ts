// SPDX-License-Identifier: CC-BY-4.0
/*
 * Pencil-style line art for the Raspberry Pi guide, computed at build time.
 *
 * Every shape becomes one or two slightly irregular paths, as a hand draws
 * them: ends that overshoot, sides that bow a little, and a second, lighter
 * stroke beside the first. A seeded generator keeps each drawing the same
 * from one build to the next. Each stroke carries when it starts and how long
 * it takes to draw, so the page can draw the picture live (Ink.astro).
 */

/** What a stroke is, by its class in Ink.astro: ink (k), its lighter double
 *  (g), white highlight (w), hatching (h), dim detail (d), signal flow (f). */
export type Kind = 'k' | 'g' | 'w' | 'h' | 'd' | 'f';

export interface Stroke {
  d: string;
  c: Kind;
  /** Start and duration of the drawing, in seconds. */
  t: number;
  u: number;
}

export interface Opts {
  c?: Kind;
  /** Draw a lighter second stroke beside it (default: for ink). */
  ghost?: boolean;
  /** Seconds to draw it; by default from its length. */
  dur?: number;
  rough?: number;
}

/** What is not a stroke: lit screens, labels, pixel blocks and small
 *  moving details, each appearing at its time `t` (Scene.astro). */
export type Extra =
  | { e: 'glow'; x: number; y: number; w: number; h: number; r: number; t: number }
  | { e: 'text'; x: number; y: number; text: string; t: number; size: number; anchor: 'start' | 'middle' | 'end'; cls: string; w?: number }
  | { e: 'blocks'; x: number; y: number; s: number; g: number; cells: [number, number][]; t: number; dt: number; cls: string }
  | { e: 'led'; x: number; y: number; r: number; t: number }
  | { e: 'tap'; x: number; y: number; r: number; t: number }
  | { e: 'scan'; x: number; y: number; w: number; h: number; t: number }
  | { e: 'caret'; x: number; y: number; w: number; h: number; t: number };

type Pt = [number, number];

const f = (n: number) => (Math.round(n * 10) / 10).toString();

/** Width of a text in the drawings' mono type at a font size, in drawing units.
 *
 *  Geist Mono advances 0.6 em per character and `.ink text` (guide.css) adds
 *  0.04 em of tracking, so a label can be framed by its own width. */
export const monoWidth = (text: string, size: number) => [...text].length * size * 0.64;

export class Sketch {
  readonly strokes: Stroke[] = [];
  readonly extras: Extra[] = [];
  private s: number;
  private ox = 0;
  private oy = 0;
  private k = 1;
  /** The time the next stroke starts. */
  t = 0;
  /** Seconds per unit of length drawn. */
  pace = 1 / 260;

  constructor(seed: number) {
    this.s = seed >>> 0 || 1;
  }

  private rnd() {
    this.s = (Math.imul(this.s, 1664525) + 1013904223) >>> 0;
    return this.s / 4294967296;
  }
  private j(a: number) {
    return (this.rnd() - 0.5) * 2 * a;
  }
  private p(x: number, y: number): Pt {
    return [this.ox + x * this.k, this.oy + y * this.k];
  }

  /** Later coordinates are placed at (x, y), scaled by k. */
  place(x = 0, y = 0, k = 1) {
    this.ox = x;
    this.oy = y;
    this.k = k;
    return this;
  }
  at(t: number) {
    this.t = t;
    return this;
  }

  /** Where the strokes drawn from now on start, for fit(). */
  mark() {
    return this.strokes.length;
  }
  /** Retimes the strokes drawn since `from` to draw between t0 and t1. */
  fit(from: number, t0: number, t1: number) {
    const part = this.strokes.slice(from);
    if (part.length === 0) return this;
    const a = Math.min(...part.map((p) => p.t));
    const b = Math.max(...part.map((p) => p.t + p.u));
    const k = (t1 - t0) / (b - a || 1);
    for (const p of part) {
      p.t = t0 + (p.t - a) * k;
      p.u = Math.max(0.08, p.u * k);
    }
    this.t = t1;
    return this;
  }
  /** The path of the last stroke drawn, for a flow along it. */
  last(back = 0) {
    return this.strokes[this.strokes.length - 1 - back].d;
  }
  flow(d: string, t: number) {
    this.strokes.push({ d, c: 'f', t, u: 1 });
    return this;
  }

  glow(x: number, y: number, w: number, h: number, t: number, r = 2) {
    const [px, py] = this.p(x, y);
    this.extras.push({ e: 'glow', x: px, y: py, w: w * this.k, h: h * this.k, r: r * this.k, t });
    return this;
  }
  /** A label; with `w`, it is drawn exactly that wide, whatever font the page falls back to. */
  text(x: number, y: number, text: string, t: number, o: { size?: number; anchor?: 'start' | 'middle' | 'end'; cls?: string; w?: number } = {}) {
    const [px, py] = this.p(x, y);
    const w = o.w === undefined ? undefined : o.w * this.k;
    this.extras.push({ e: 'text', x: px, y: py, text, t, size: (o.size ?? 11) * this.k, anchor: o.anchor ?? 'start', cls: o.cls ?? 'lbl', w });
    return this;
  }
  /** Square pixel blocks of side `size`, on a grid of `pitch`. */
  blocks(x: number, y: number, size: number, cells: [number, number][], t: number, dt = 0.04, cls = 'blk', pitch = size * 1.3) {
    const [px, py] = this.p(x, y);
    this.extras.push({ e: 'blocks', x: px, y: py, s: size * this.k, g: pitch * this.k, cells, t, dt, cls });
    return this;
  }
  led(x: number, y: number, t: number, r = 2) {
    const [px, py] = this.p(x, y);
    this.extras.push({ e: 'led', x: px, y: py, r: r * this.k, t });
    return this;
  }
  tap(x: number, y: number, t: number, r = 9) {
    const [px, py] = this.p(x, y);
    this.extras.push({ e: 'tap', x: px, y: py, r: r * this.k, t });
    return this;
  }
  scan(x: number, y: number, w: number, h: number, t: number) {
    const [px, py] = this.p(x, y);
    this.extras.push({ e: 'scan', x: px, y: py, w: w * this.k, h: h * this.k, t });
    return this;
  }
  caret(x: number, y: number, w: number, h: number, t: number) {
    const [px, py] = this.p(x, y);
    this.extras.push({ e: 'caret', x: px, y: py, w: w * this.k, h: h * this.k, t });
    return this;
  }

  /** One rough segment, in output coordinates. */
  private seg([x1, y1]: Pt, [x2, y2]: Pt, r: number, move = true) {
    const len = Math.hypot(x2 - x1, y2 - y1) || 1;
    const ux = (x2 - x1) / len;
    const uy = (y2 - y1) / len;
    const o1 = this.rnd() * 0.7 * r;
    const o2 = this.rnd() * 0.9 * r;
    const ax = x1 - ux * o1 + this.j(r * 0.35);
    const ay = y1 - uy * o1 + this.j(r * 0.35);
    const bx = x2 + ux * o2 + this.j(r * 0.35);
    const by = y2 + uy * o2 + this.j(r * 0.35);
    const at = 0.35 + this.rnd() * 0.3;
    const bow = this.j(Math.min(len * 0.025, r * 1.4));
    const cx = x1 + (x2 - x1) * at - uy * bow;
    const cy = y1 + (y2 - y1) * at + ux * bow;
    return `${move ? `M${f(ax)} ${f(ay)}` : ''}Q${f(cx)} ${f(cy)} ${f(bx)} ${f(by)}`;
  }

  private add(build: (r: number) => { d: string; len: number }, o: Opts) {
    const c = o.c ?? 'k';
    const r = (o.rough ?? 1.7) * (c === 'h' ? 0.6 : 1);
    const first = build(r);
    const u = o.dur ?? Math.min(0.9, Math.max(0.12, first.len * this.pace));
    this.strokes.push({ d: first.d, c, t: this.t, u });
    if (o.ghost ?? c === 'k') {
      this.strokes.push({ d: build(r * 2).d, c: 'g', t: this.t + u * 0.35, u });
    }
    this.t += u * 0.7;
    return this;
  }

  /** Straight lines through the points, each side its own stroke. */
  poly(pts: Pt[], o: Opts = {}) {
    return this.add((r) => {
      const q = pts.map(([x, y]) => this.p(x, y));
      let d = '';
      let len = 0;
      for (let i = 1; i < q.length; i++) {
        d += this.seg(q[i - 1], q[i], r);
        len += Math.hypot(q[i][0] - q[i - 1][0], q[i][1] - q[i - 1][1]);
      }
      return { d, len };
    }, o);
  }
  line(x1: number, y1: number, x2: number, y2: number, o: Opts = {}) {
    return this.poly([[x1, y1], [x2, y2]], o);
  }
  rect(x: number, y: number, w: number, h: number, o: Opts = {}) {
    return this.poly([[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]], o);
  }

  /** A smooth curve through the points (or a closed loop). */
  curve(pts: Pt[], o: Opts & { closed?: boolean } = {}) {
    return this.add((r) => {
      let q = pts.map(([x, y]) => this.p(x, y)).map(([x, y]) => [x + this.j(r * 0.5), y + this.j(r * 0.5)] as Pt);
      if (o.closed) q = [...q, q[0], q[1]];
      const mid = (a: Pt, b: Pt): Pt => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
      let d = o.closed ? `M${f(mid(q[0], q[1])[0])} ${f(mid(q[0], q[1])[1])}` : `M${f(q[0][0])} ${f(q[0][1])}`;
      let len = 0;
      const start = o.closed ? 1 : 1;
      for (let i = start; i < q.length - 1; i++) {
        const m = mid(q[i], q[i + 1]);
        d += `Q${f(q[i][0])} ${f(q[i][1])} ${f(m[0])} ${f(m[1])}`;
        len += Math.hypot(q[i][0] - q[i - 1][0], q[i][1] - q[i - 1][1]);
      }
      if (!o.closed) {
        const last = q[q.length - 1];
        d += `L${f(last[0])} ${f(last[1])}`;
      }
      return { d, len };
    }, o);
  }

  /** A rectangle with rounded corners, drawn in one stroke. */
  rrect(x: number, y: number, w: number, h: number, rad: number, o: Opts = {}) {
    return this.add((r) => {
      const P = (a: number, b: number) => this.p(a, b);
      const c: [Pt, Pt, Pt][] = [
        [P(x + w - rad, y), P(x + w, y), P(x + w, y + rad)],
        [P(x + w, y + h - rad), P(x + w, y + h), P(x + w - rad, y + h)],
        [P(x + rad, y + h), P(x, y + h), P(x, y + h - rad)],
        [P(x, y + rad), P(x, y), P(x + rad, y)],
      ];
      let d = '';
      let from = P(x + rad, y);
      const start = this.seg(from, c[0][0], r);
      d += start;
      for (let i = 0; i < 4; i++) {
        const [, ctl, end] = c[i];
        d += `Q${f(ctl[0] + this.j(r * 0.3))} ${f(ctl[1] + this.j(r * 0.3))} ${f(end[0])} ${f(end[1])}`;
        if (i < 3) d += this.seg(end, c[i + 1][0], r, false);
        from = end;
      }
      d += this.seg(from, P(x + rad + 4 * this.k, y), r * 0.6, false);
      return { d, len: 2 * (w + h) * this.k };
    }, o);
  }

  /** A circle or an ellipse, closing a little past where it started. */
  ellipse(cx: number, cy: number, rx: number, ry = rx, o: Opts = {}) {
    const n = 9;
    const a0 = this.rnd() * Math.PI * 2;
    const pts: Pt[] = [];
    for (let i = 0; i <= n + 1; i++) {
      const a = a0 + (i / n) * Math.PI * 2;
      const wob = 1 + this.j(0.045);
      pts.push([cx + Math.cos(a) * rx * wob, cy + Math.sin(a) * ry * wob]);
    }
    return this.curve(pts, { ...o, rough: (o.rough ?? 1) * 0.4 });
  }

  /** Diagonal hatching inside a rectangle, in one stroke. */
  hatch(x: number, y: number, w: number, h: number, gap = 4, o: Opts = {}) {
    return this.add((r) => {
      let d = '';
      let len = 0;
      for (let k = -h + gap / 2; k < w; k += gap) {
        const s0 = Math.max(0, -k);
        const s1 = Math.min(h, w - k);
        if (s1 - s0 < 1) continue;
        const a = this.p(x + k + s0, y + h - s0);
        const b = this.p(x + k + s1, y + h - s1);
        d += this.seg(a, b, r * 0.5);
        len += Math.hypot(b[0] - a[0], b[1] - a[1]);
      }
      return { d, len: len * 0.35 };
    }, { ghost: false, c: 'h', ...o });
  }

  /** Short marks in a row, such as a header's pins, in one stroke. */
  dots(pts: Pt[], o: Opts = {}) {
    return this.add(() => {
      const d = pts
        .map(([x, y]) => this.p(x, y))
        .map(([x, y]) => `M${f(x)} ${f(y)}h${f(0.01 + this.rnd() * 0.4)}`)
        .join('');
      return { d, len: pts.length * 6 };
    }, { ghost: false, ...o });
  }
}
