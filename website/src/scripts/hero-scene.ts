// SPDX-License-Identifier: CC-BY-4.0
// The hero scene's motion (components/HeroScene.astro): a window travels from
// the laptop to the tablet and back, going as video while it moves and exact
// once still; paused while off screen, and still where motion is reduced.

const ease = (x: number) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
// One loop: still on the laptop, to the tablet, still, back, still (seconds).
const PLAN = [
  { to: 0, for: 1.4 },
  { to: 1, for: 2.2 },
  { to: 1, for: 2.6 },
  { to: 0, for: 2.2 },
  { to: 0, for: 1.2 },
];
const LOOP = PLAN.reduce((t, p) => t + p.for, 0);
// Tiles turn exact a moment after the window stops (150 ms on a real link,
// shown slower here so it can be seen).
const SETTLE = 0.45;

for (const fig of document.querySelectorAll<HTMLElement>('[data-scene]')) {
  const stage = fig.querySelector<HTMLElement>('.stage')!;
  const screens = [...fig.querySelectorAll<HTMLElement>('[data-screen] .screen')];
  const copies = [...fig.querySelectorAll<HTMLElement>('[data-traveler]')];
  const chips = [...fig.querySelectorAll<HTMLElement>('[data-chip]')];
  const cursor = fig.querySelector<SVGSVGElement>('[data-cursor]');
  const button = fig.querySelector<HTMLButtonElement>('[data-pause]')!;
  const labels = { exact: fig.querySelector('.chip.exact')?.textContent ?? '', video: fig.querySelector('.chip.video')?.textContent ?? '' };
  const reduce = matchMedia('(prefers-reduced-motion: reduce)');
  let paused = reduce.matches;
  let visible = true;
  let clock = 0;
  let last = performance.now();
  let stillFor = 99;
  let geo = { a: { x: 0, y: 0 }, b: { x: 0, y: 0 }, origins: [] as { x: number; y: number }[], w: 0, h: 0 };

  const measure = () => {
    const st = stage.getBoundingClientRect();
    const [lap, tab] = screens.map((e) => e.getBoundingClientRect());
    const w = lap.width * 0.32;
    const h = lap.height * 0.44;
    geo = {
      a: { x: lap.left - st.left + lap.width * 0.07, y: lap.top - st.top + lap.height * 0.47 },
      b: { x: tab.left - st.left + tab.width * 0.96 - w, y: tab.top - st.top + tab.height * 0.3 },
      origins: [lap, tab].map((r) => ({ x: r.left - st.left, y: r.top - st.top })),
      w,
      h,
    };
    copies.forEach((c) => {
      c.style.width = `${w}px`;
      c.style.height = `${h}px`;
    });
  };

  // Where the window is at time t of the loop: 0 on the laptop, 1 on the tablet.
  const at = (t: number) => {
    let from = 0;
    for (const p of PLAN) {
      if (t < p.for) return { k: from + (p.to - from) * ease(t / p.for), moving: p.to !== from };
      t -= p.for;
      from = p.to;
    }
    return { k: from, moving: false };
  };

  const draw = (dt: number) => {
    const { k, moving } = at(clock % LOOP);
    stillFor = moving ? 0 : stillFor + dt;
    const x = geo.a.x + (geo.b.x - geo.a.x) * k;
    const y = geo.a.y + (geo.b.y - geo.a.y) * k;
    copies.forEach((c, i) => {
      const o = geo.origins[i];
      if (o) c.style.transform = `translate3d(${(x - o.x).toFixed(1)}px, ${(y - o.y).toFixed(1)}px, 0)`;
    });
    if (cursor) {
      const cx = x + geo.w * 0.52;
      const cy = y + geo.h * 0.1;
      cursor.style.transform = `translate3d(${cx.toFixed(1)}px, ${cy.toFixed(1)}px, 0)`;
    }
    const video = stillFor < SETTLE;
    fig.dataset.state = video ? 'video' : 'exact';
    for (const chip of chips) chip.textContent = video ? labels.video : labels.exact;
  };

  const frame = (now: number) => {
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    if (!paused && visible) {
      clock += dt;
      draw(dt);
    }
    requestAnimationFrame(frame);
  };

  const setPaused = (p: boolean) => {
    paused = p;
    fig.classList.toggle('paused', p);
    button.setAttribute('aria-pressed', String(p));
    button.textContent = (p ? button.dataset.playLabel : button.dataset.pauseLabel) ?? '';
  };
  button.addEventListener('click', () => setPaused(!paused));
  new IntersectionObserver(([e]) => (visible = e.isIntersecting)).observe(stage);
  new ResizeObserver(() => {
    measure();
    draw(0);
  }).observe(stage);
  measure();
  // Still where motion is reduced: the window rests on the tablet, exact.
  clock = paused ? PLAN[0].for + PLAN[1].for + 1 : 0;
  stillFor = paused ? 99 : 0;
  draw(0);
  setPaused(paused);
  requestAnimationFrame(frame);
}
