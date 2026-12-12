// SPDX-License-Identifier: CC-BY-4.0
/*
 * The Raspberry Pi guide's script (RaspberryGuide.astro): the two ways as
 * tabs, the drawings drawn once in view, the copy buttons, printing, and the
 * language chosen in a menu kept, as the rest of the site keeps it.
 */

type Way = 'screen' | 'phone';
const WAYS: Way[] = ['screen', 'phone'];

function tabs() {
  const list = document.querySelector<HTMLElement>('[data-tabs]');
  if (!list) return;
  const tabFor = (w: Way) => document.getElementById(`tab-${w}`) as HTMLAnchorElement;
  const panelFor = (w: Way) => document.getElementById(w) as HTMLElement;
  const show = (w: Way, focus = false) => {
    for (const other of WAYS) {
      const on = other === w;
      tabFor(other).setAttribute('aria-selected', String(on));
      tabFor(other).tabIndex = on ? 0 : -1;
      panelFor(other).hidden = !on;
    }
    if (focus) tabFor(w).focus();
  };
  const fromHash = (): Way => {
    const id = location.hash.slice(1);
    if (WAYS.includes(id as Way)) return id as Way;
    const owner = id ? document.getElementById(id)?.closest<HTMLElement>('[data-panel]') : null;
    return (owner?.dataset.panel as Way) ?? 'screen';
  };
  show(fromHash());
  // A tab, or a link to a way, shows that way and scrolls to it.
  const go = (w: Way, scrollTo: HTMLElement) => {
    show(w);
    history.replaceState(null, '', `#${w}`);
    scrollTo.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
  };
  for (const tab of list.querySelectorAll<HTMLAnchorElement>('[data-tab]')) {
    tab.addEventListener('click', (e) => {
      e.preventDefault();
      show(tab.dataset.tab as Way);
      history.replaceState(null, '', `#${tab.dataset.tab}`);
    });
  }
  for (const link of document.querySelectorAll<HTMLAnchorElement>('[data-tab-link]')) {
    link.addEventListener('click', (e) => {
      e.preventDefault();
      go(link.dataset.tabLink as Way, document.getElementById('ways') ?? panelFor(link.dataset.tabLink as Way));
    });
  }
  list.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    const current = WAYS.find((w) => tabFor(w).getAttribute('aria-selected') === 'true') ?? 'screen';
    show(current === 'screen' ? 'phone' : 'screen', true);
  });
  addEventListener('hashchange', () => show(fromHash()));
}

function drawings() {
  const all = [...document.querySelectorAll<SVGElement>('[data-draw]')];
  if (!document.documentElement.classList.contains('pi-anim')) return;
  const io = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        entry.target.classList.add('on');
        io.unobserve(entry.target);
      }
    },
    { threshold: 0.3 },
  );
  for (const svg of all) io.observe(svg);
  // The hero's drawing can be drawn again.
  const replay = document.querySelector<HTMLButtonElement>('[data-replay]');
  const hero = document.querySelector<SVGElement>('.hero-ink');
  if (replay && hero) {
    replay.hidden = false;
    replay.addEventListener('click', () => {
      hero.classList.remove('on');
      void hero.getBoundingClientRect();
      hero.classList.add('on');
    });
  }
}

function copying() {
  const status = document.querySelector('[data-copy-status]');
  for (const button of document.querySelectorAll<HTMLButtonElement>('[data-pi-copy]')) {
    const label = button.querySelector('span');
    const idle = label?.textContent ?? '';
    let timer: ReturnType<typeof setTimeout> | undefined;
    button.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(button.dataset.piCopy ?? '');
      } catch {
        // No clipboard: select the command, to copy it by hand.
        const code = button.previousElementSibling;
        if (code) getSelection()?.selectAllChildren(code);
        return;
      }
      const done = button.dataset.done ?? '';
      if (label) label.textContent = done;
      if (status) status.textContent = done;
      button.classList.add('done');
      clearTimeout(timer);
      timer = setTimeout(() => {
        if (label) label.textContent = idle;
        if (status) status.textContent = '';
        button.classList.remove('done');
      }, 2000);
    });
  }
}

function printing() {
  for (const button of document.querySelectorAll<HTMLButtonElement>('[data-print]')) {
    button.addEventListener('click', () => print());
  }
}

function languages() {
  const key = document.querySelector<HTMLElement>('[data-storage-key]')?.dataset.storageKey;
  if (key) {
    for (const link of document.querySelectorAll<HTMLAnchorElement>('a[data-lang]')) {
      link.addEventListener('click', () => {
        try {
          localStorage.setItem(key, link.dataset.lang ?? '');
        } catch {
          // Storage unavailable: nothing to keep.
        }
      });
    }
  }
  const menu = document.querySelector<HTMLDetailsElement>('details.lang');
  if (menu) {
    document.addEventListener('pointerdown', (e) => {
      if (menu.open && !menu.contains(e.target as Node)) menu.open = false;
    });
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && menu.open) {
        menu.open = false;
        menu.querySelector('summary')?.focus();
      }
    });
  }
}

export function startGuide() {
  tabs();
  drawings();
  copying();
  printing();
  languages();
}
