// SPDX-License-Identifier: AGPL-3.0-only
//
// Sway, for browser tests run in a headless Sway session: its outputs, what
// it draws on one, and how a page's picture compares with it.

const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

const swaymsg = (...args) => execFileSync('swaymsg', args).toString();
const outputs = () => JSON.parse(swaymsg('-t', 'get_outputs', '-r'));

async function until(check, what, tries = 100) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(typeof what === 'function' ? what() : what);
}

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

// The monitor `name` as Sway draws it, pointer included, as RGB.
function drawn(name, dir) {
  const file = path.join(dir, 'drawn.ppm');
  execFileSync('grim', ['-c', '-t', 'ppm', '-o', name, file]);
  const data = fs.readFileSync(file);
  const header = data.toString('latin1', 0, 64).split(/\s+/);
  const [width, height] = [Number(header[1]), Number(header[2])];
  const start = data.length - width * height * 3;
  return { width, height, rgb: data.subarray(start) };
}

// Pixels of the page's picture that differ from what Sway draws.
async function differing(page, name, dir) {
  const rgba = await page.evaluate(async () => {
    const m = await import('./vitral_web.js');
    return Array.from((await m.picture()) || []);
  });
  const { width, height, rgb } = drawn(name, dir);
  if (rgba.length !== width * height * 4) return `a picture of ${rgba.length / 4} pixels for ${width}x${height}`;
  let differ = 0;
  for (let i = 0; i < width * height; i++) {
    if (rgba[4 * i] !== rgb[3 * i] || rgba[4 * i + 1] !== rgb[3 * i + 1] || rgba[4 * i + 2] !== rgb[3 * i + 2]) differ++;
  }
  return differ;
}

module.exports = { swaymsg, outputs, until, overlay, drawn, differing };
