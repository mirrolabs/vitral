// SPDX-License-Identifier: CC-BY-4.0
/*
 * The shape of the Raspberry Pi guide's copy, one file per language
 * (./<lang>.ts). English (./en.ts) is the reference text; the others
 * translate it. Fixed-length lists keep every language in step with the
 * guide's structure (./guide.ts). Text between backticks is shown as code
 * and is never translated; commands live in ./commands.ts.
 */

type Tuple<T, N extends number, A extends T[] = []> = A['length'] extends N ? A : Tuple<T, N, [...A, T]>;

export interface Item {
  title: string;
  desc: string;
}
export interface Qa {
  q: string;
  a: string;
}

export interface RaspberryCopy {
  meta: { title: string; description: string };
  nav: { skip: string; home: string; screen: string; phone: string; language: string; pdf: string };
  hero: {
    kicker: string;
    title: string;
    dim: string;
    sub: string;
    ctaScreen: string;
    ctaPhone: string;
    replay: string;
    facts: Tuple<string, 3>;
    scene: { label: string; board: string; tv: string; phone: string };
  };
  ui: {
    choose: string;
    need: string;
    steps: string;
    /** A step's name for screen readers; `{n}` is its number. */
    step: string;
    tips: string;
    works: string;
    video: string;
    trouble: string;
    copy: string;
    copied: string;
  };
  screen: {
    tab: string;
    tabDesc: string;
    kicker: string;
    title: string;
    dim: string;
    lead: string;
    need: Tuple<Item, 5>;
    steps: Tuple<Item, 7>;
    tips: Tuple<Item, 3>;
    usb: Item;
    other: Item;
    trouble: Tuple<Qa, 6>;
  };
  phone: {
    tab: string;
    tabDesc: string;
    kicker: string;
    title: string;
    dim: string;
    lead: string;
    need: Tuple<Item, 5>;
    steps: Tuple<Item, 7>;
    works: Tuple<Item, 4>;
    monitor: Item;
    video: Tuple<Item, 3>;
    status: string;
    other: Item;
    trouble: Tuple<Qa, 6>;
  };
  pdf: {
    kicker: string;
    title: string;
    dim: string;
    lead: string;
    download: string;
    print: string;
    hint: string;
    english: string;
  };
  footer: { about: string; home: string; download: string; made: string; crumb: string };
}
