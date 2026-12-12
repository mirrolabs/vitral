// SPDX-License-Identifier: CC-BY-4.0
// The copy of the developers' section and of the commercial licensing line;
// English (./en.ts) is the reference text.

export interface DevCopy {
  /** The licensing line under the contact row of the footer: `free`, then
   *  `commercial` followed by the contact email. */
  licensing: {
    free: string;
    commercial: string;
  };
  /** The home page's section for developers and AI agents. */
  dev: {
    kicker: string;
    title: string;
    dim: string;
    /** One short sentence. */
    lead: string;
    /** Six cards of one short line each: receiver, text, changes, input,
     *  protocol, crates. */
    items: { title: string; desc: string }[];
    docs: string;
  };
}
