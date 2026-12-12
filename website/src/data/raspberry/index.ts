// SPDX-License-Identifier: CC-BY-4.0
// The Raspberry Pi guide's copy in every language of the site.
import type { Lang } from '../site';
import type { RaspberryCopy } from './types';
import es from './es';
import en from './en';
import pt from './pt';
import fr from './fr';
import de from './de';
import it from './it';
import nl from './nl';
import pl from './pl';
import ru from './ru';
import uk from './uk';
import tr from './tr';
import zh from './zh';
import zhTw from './zh-tw';
import ja from './ja';
import ko from './ko';
import id from './id';
import vi from './vi';
import hi from './hi';

export const raspberry: Record<Lang, RaspberryCopy> = {
  es, en, pt, fr, de, it, nl, pl, ru, uk, tr, zh, 'zh-tw': zhTw, ja, ko, id, vi, hi,
};
export type { RaspberryCopy };
