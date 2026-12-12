// SPDX-License-Identifier: CC-BY-4.0
import type { IconName } from './PixelIcon.astro';
import type { Guide } from '../data/guides';

/** The pixel icon of each guide, in lists and on its page. */
export const GUIDE_ICONS: Record<Guide, IconName> = {
  windows: 'os',
  linux: 'terminal',
  wireless: 'wifi',
};
