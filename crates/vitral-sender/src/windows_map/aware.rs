// SPDX-License-Identifier: AGPL-3.0-only
//! One receiver's look at the windows, frame by frame: which windows play,
//! which tiles of what changed may show the video, and which change of a
//! window is a scene change.

use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::{Fence, Map, MIXED};
use crate::motion::TILE;
use crate::screen::moves::Seen;
use crate::screen::{Latest, WindowClass, WindowRect};
use crate::video::ReceiverVideo;

/// Tiles of one window that change in one look for its change to be large:
/// some 200 by 200 pixels, as a change worth the video elsewhere
/// ([`crate::video`]'s small changes). A smaller change of a window that
/// does not play goes exactly: a menu's item lit, a taskbar's clock.
const LARGE: usize = 40;
/// The fewest rows of tiles a large change of a window spans, and the
/// lowest window whose change may be large, in pixels: a thin strip, as a
/// window's progress bar or a taskbar 84 pixels high, never plays, however
/// many of its tiles its animations change.
const LEAST_ROWS: u32 = 4;
const LEAST_HEIGHT: u32 = 160;
/// Tiles of one window that change in one look for its change to be large
/// over fewer than [`LEAST_ROWS`] rows: a band across the window, as a page
/// flicked by a finger shows at first, 222 tiles over 3 rows on a phone. Sent
/// exactly, such a band went down the screen in parts before the video took
/// over. A progress bar or a taskbar changes far fewer.
const WIDE: usize = 150;
/// How long a window plays after its last large change: the small changes
/// of a film's quiet moments stay in the video.
const PLAYING_FOR: Duration = Duration::from_secs(1);
/// How long a window must play before the tiles around what moves in it
/// stay out of the video: a film, not a menu that opens.
const STEADY_AFTER: Duration = Duration::from_secs(1);
/// The share of the layer's tiles, as a divisor, that a window must own for
/// a change of all of it to be a scene change: an eighth. A key frame codes
/// the whole layer, which a dialog's change is not worth.
const SCENE_LAYER: usize = 8;
/// The share of a window's tiles, as a divisor, that entering the video at
/// once makes a scene change of it: half, as for the whole layer.
const SCENE_WINDOW: usize = 2;

/// What one look lets show of what changed ([`Hook::touched`]): the tiles
/// that may show the video, those of them that animate, and the latest
/// picture's instant.
pub(crate) type Kept = (Vec<(u32, u32)>, Vec<(u32, u32)>, Option<Instant>);

/// The desktop's identifier among the windows that play.
const DESKTOP: u64 = u64::MAX;

/// A window whose content moves.
#[derive(Debug, Clone, Copy)]
struct Play {
    id: u64,
    since: Instant,
    last: Instant,
    /// Said in the log that it plays steadily.
    told: bool,
}

/// What one receiver's sender knows of the windows between looks.
#[derive(Debug)]
pub(crate) struct Aware {
    program: &'static str,
    plays: Vec<Play>,
    /// The windows of the last look, to tell those that kept their place.
    rects: Vec<WindowRect>,
    /// Said in the log that the video follows the windows.
    told: bool,
    /// The last window said in the log to be copied in blocks.
    blocks_told: Option<u64>,
    /// The windows of the look that are the system's shell
    /// ([`crate::screen::moves::Seen::shell`]).
    shell: Vec<u64>,
    /// The classes of the windows of the look, for the log.
    classes: Vec<WindowClass>,
    /// Why the tiles of the last look stayed out of the video, if they did.
    verdict: Verdict,
    /// The tiles of the last look's change that animate ([`animating`]).
    eager: Vec<(u32, u32)>,
    /// The windows of the last look, and those that left or entered the
    /// list of late ([`animating`]).
    listed: Option<Vec<WindowRect>>,
    animating: Vec<animating::Animating>,
}

/// A change of one window, most of whose tiles entered the video at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Scene {
    /// Where the window is on the screen.
    pub(crate) area: Rect,
    pub(crate) entered: usize,
    pub(crate) owned: usize,
}

/// One look of a receiver's video at the windows: the map of the tiles, and
/// the tiles that showed the video before it.
pub(crate) struct Hook<'a> {
    aware: &'a mut Aware,
    look: Option<(Map, Vec<WindowRect>)>,
    shown: Vec<bool>,
    scene: Option<Scene>,
    now: Instant,
}

impl Aware {
    pub(crate) fn new(program: &'static str) -> Self {
        Self {
            program,
            plays: Vec::new(),
            rects: Vec::new(),
            told: false,
            blocks_told: None,
            shell: Vec::new(),
            classes: Vec::new(),
            verdict: Verdict::default(),
            eager: Vec::new(),
            listed: None,
            animating: Vec::new(),
        }
    }

    /// Says in the log, once for each window in a row, that window `id`
    /// moved and was copied in `copied` of `tried` blocks
    /// ([`crate::screen::moves::blocks`]), its whole copy not matching.
    pub(crate) fn copied_in_blocks(&mut self, id: u64, copied: usize, tried: usize) {
        if self.blocks_told.replace(id) != Some(id) {
            say!(
                self.program,
                "windows: window {id:x} moved; its whole copy did not match, so {copied} of \
                 its {tried} blocks are copied and the rest goes exactly"
            );
        }
    }

    /// Forgets the windows that stopped playing at `now`, saying so of one
    /// that played steadily.
    fn expire(&mut self, now: Instant) {
        let program = self.program;
        self.plays.retain(|p| {
            let playing = now.saturating_duration_since(p.last) < PLAYING_FOR;
            if !playing && p.told {
                say!(program, "windows: window {:x} stopped playing", p.id);
            }
            playing
        });
    }

    fn playing(&self, id: u64) -> Option<&Play> {
        self.plays.iter().find(|p| p.id == id)
    }

    /// True if window `id` has played since [`STEADY_AFTER`] at `now`.
    fn steady(&self, id: u64, now: Instant) -> bool {
        self.playing(id)
            .is_some_and(|p| now.saturating_duration_since(p.since) >= STEADY_AFTER)
    }

    /// The fence of the tiles of `map` for `list` at `now` ([`Fence`]):
    /// tiles join within a window, or within the last place of one that
    /// left the list while it animates; around what moves too, but in a
    /// window that plays steadily, whose tiles the fence names.
    pub(crate) fn fence(&self, map: &Map, list: &[WindowRect], now: Instant) -> Fence {
        let steady: Vec<bool> = (0..=list.len())
            .map(|o| self.steady(id_of(list, o as u32), now))
            .collect();
        let steady = |o: u32| steady.get(o as usize).copied().unwrap_or(false);
        let (owner, ring) = self.animated_owners(map, list);
        // The edge ring of a window's last place enters the video only where
        // it changed itself ([`animating`]).
        let halo = (map.owner.iter().zip(&ring))
            .map(|(&o, &ring)| o != MIXED && !steady(o) && !ring)
            .collect();
        // A film plays in a window's own tiles, not where another animates.
        let plays = (map.owner.iter().zip(&owner))
            .map(|(&o, &fenced)| o == fenced && o != MIXED && steady(o))
            .collect();
        Fence::new(owner, halo).playing(plays)
    }

    /// Of the tiles `touched` in one look at `now`, those that may show the
    /// video, and a scene change, if one window changed whole. Mixed tiles
    /// never may, nor those of the desktop or of the shell's windows, a
    /// taskbar or a selection rectangle drawn on the desktop; the tiles of
    /// another window may if its change is large ([`large`]), it plays, or a
    /// finger draws (`drag`). Tiles `shown` before the look count as
    /// already in the video for the scene change.
    pub(crate) fn filter(
        &mut self,
        (map, list): (&Map, &[WindowRect]),
        touched: Vec<(u32, u32)>,
        (shown, drag): (&[bool], bool),
        now: Instant,
    ) -> (Vec<(u32, u32)>, Option<Scene>) {
        let owners = list.len() + 1;
        let (mut count, mut entering) = (vec![0usize; owners], vec![0usize; owners]);
        let mut spans = vec![(u32::MAX, 0u32); owners];
        let mut mixed = 0;
        for &t in &touched {
            let o = map.at(t) as usize;
            // What a window that left its place uncovered is that window's
            // animation, not a change of the window below ([`animating`]).
            if o < owners && self.in_animation(map, list, t) {
                continue;
            }
            if o < owners {
                count[o] += 1;
                spans[o] = (spans[o].0.min(t.1), spans[o].1.max(t.1));
                let i = (t.1 * map.columns + t.0) as usize;
                entering[o] += usize::from(!shown.get(i).copied().unwrap_or(false));
            } else {
                mixed += 1;
            }
        }
        let mut scene: Option<Scene> = None;
        let total = map.owner.len();
        let mut allowed = vec![drag; owners];
        for o in 0..owners {
            let id = id_of(list, o as u32);
            if o == list.len() || self.shell.contains(&id) {
                allowed[o] = false;
                continue;
            }
            if !large(count[o], spans[o], list[o].height) {
                allowed[o] |= self.playing(id).is_some() || self.entered(id);
                continue;
            }
            allowed[o] = true;
            match self.plays.iter_mut().find(|p| p.id == id) {
                Some(p) => p.last = now,
                None => self.plays.push(Play {
                    id,
                    since: now,
                    last: now,
                    told: false,
                }),
            }
            let owned = map.owned[o];
            let kept_place = self.rects.contains(&list[o]);
            if kept_place
                && owned.saturating_mul(SCENE_LAYER) >= total
                && entering[o].saturating_mul(SCENE_WINDOW) >= owned
                && scene.is_none_or(|s| s.entered < entering[o])
            {
                scene = Some(Scene {
                    area: on_screen(&list[o]),
                    entered: entering[o],
                    owned,
                });
            }
        }
        self.say_steady(list, now);
        // The last place of a window that left the list animates whatever
        // is below it now ([`animating`]).
        let kept: Vec<(u32, u32)> = touched
            .into_iter()
            .filter(|&t| {
                allowed.get(map.at(t) as usize).copied().unwrap_or(false)
                    || self.in_animation(map, list, t)
            })
            .collect();
        for &t in &kept {
            if let Some(a) = allowed.get_mut(map.at(t) as usize) {
                *a = true;
            }
        }
        self.eager = self.animating_tiles(map, list, &kept);
        self.verdict = self.judge(list, (&count, &spans, mixed), &allowed);
        (kept, scene)
    }

    /// Looks at the windows `seen` lists, for a layer over `grid` on a
    /// screen of `screen`, at `now`: the map of its tiles, the windows, and
    /// the fence of its tiles ([`Self::fence`]). Returns `None` without a
    /// list in stacking order: then no window decides where the video shows.
    pub(crate) fn look(
        &mut self,
        seen: Seen,
        screen: (u32, u32),
        grid: Rect,
        now: Instant,
    ) -> Option<(Map, Vec<WindowRect>, Fence)> {
        if !seen.stacked || seen.now.is_empty() {
            return None;
        }
        if !self.told {
            self.told = true;
            say!(
                self.program,
                "windows: {} windows listed in stacking order: the video shows only \
                 inside windows whose content moves, never under a window above them",
                seen.now.len()
            );
        }
        self.expire(now);
        self.note_listed(&seen.now, &seen.shell, now);
        self.shell = seen.shell;
        self.classes = seen.classes;
        let map = Map::new(&seen.now, screen, grid);
        let fence = self.fence(&map, &seen.now, now);
        Some((map, seen.now, fence))
    }

    /// Says in the log which windows began to play steadily.
    fn say_steady(&mut self, list: &[WindowRect], now: Instant) {
        for p in &mut self.plays {
            if p.told || now.saturating_duration_since(p.since) < STEADY_AFTER {
                continue;
            }
            p.told = true;
            let Some(w) = list.iter().find(|w| w.id == p.id) else {
                continue;
            };
            say!(
                self.program,
                "windows: window {:x} at {},{} ({}x{}) plays: its video stays inside it, \
                 with no tiles around what moves",
                w.id,
                w.x,
                w.y,
                w.width,
                w.height
            );
        }
    }
}

/// True if a window `height` pixels high changed largely in `count` tiles
/// spanning the rows `spans` (first and last): [`LARGE`] tiles over
/// [`LEAST_ROWS`] rows, or [`WIDE`] tiles over fewer, of a window
/// [`LEAST_HEIGHT`] high at least.
fn large(count: usize, (first, last): (u32, u32), height: u32) -> bool {
    let rows = last.saturating_sub(first) + 1;
    height >= LEAST_HEIGHT && (count >= LARGE && rows >= LEAST_ROWS || count >= WIDE)
}

/// The identifier of owner `o` of a map of `list`: a window's, or
/// [`DESKTOP`].
fn id_of(list: &[WindowRect], o: u32) -> u64 {
    list.get(o as usize).map_or(DESKTOP, |w| w.id)
}

/// The part of window `w` on the screen, from its top left, as a rectangle
/// of the screen's pixels; its own size where it reaches past the left or
/// the top.
fn on_screen(w: &WindowRect) -> Rect {
    Rect::new(
        w.x.max(0) as u32,
        w.y.max(0) as u32,
        w.width.saturating_sub(w.x.min(0).unsigned_abs()),
        w.height.saturating_sub(w.y.min(0).unsigned_abs()),
    )
}

impl<'a> Hook<'a> {
    /// Starts a look of `video` at the windows `latest` lists, on a screen
    /// of `screen`, at `now`: none unless the sender asked for it and the
    /// list is in stacking order. Fences the layer's tiles ([`Fence`]).
    pub(crate) fn begin(
        aware: &'a mut Aware,
        video: &mut ReceiverVideo,
        latest: &Latest,
        screen: (u32, u32),
        now: Instant,
    ) -> Self {
        let mut hook = Self {
            aware,
            look: None,
            shown: Vec::new(),
            scene: None,
            now,
        };
        let seen: Seen = if latest.window_aware() {
            latest.windows()
        } else {
            Seen::default()
        };
        let looked = video
            .layer
            .as_ref()
            .map(|l| l.area)
            .and_then(|grid| Some((grid, hook.aware.look(seen, screen, grid, now)?)));
        let Some((grid, (map, list, fence))) = looked else {
            video.fence(Fence::default());
            return hook;
        };
        video.fence(fence);
        hook.shown = vec![false; map.owner.len()];
        for r in video.shown_areas() {
            let (c, row) = ((r.x - grid.x) / TILE, (r.y - grid.y) / TILE);
            if let Some(s) = hook.shown.get_mut((row * map.columns + c) as usize) {
                *s = true;
            }
        }
        hook.look = Some((map, list));
        hook
    }

    /// The tiles of `touched` that may show the video
    /// ([`Aware::filter`]), all of them without a look; and those of them
    /// that animate, which show it whatever the tiles' own rules
    /// ([`animating`]).
    pub(crate) fn touched(
        &mut self,
        (touched, at): (Vec<(u32, u32)>, Option<Instant>),
        drag: bool,
        now: Instant,
    ) -> Kept {
        let Some((map, list)) = &self.look else {
            return (touched, Vec::new(), at);
        };
        let (kept, scene) = self
            .aware
            .filter((map, list), touched, (&self.shown, drag), now);
        self.scene = scene;
        (kept, std::mem::take(&mut self.aware.eager), at)
    }

    /// Why the tiles of this look's change stayed out of the video, as the
    /// windows decide; `None` without a look.
    pub(crate) fn verdict(&self) -> Option<Verdict> {
        self.look.as_ref().map(|_| self.aware.verdict.clone())
    }

    /// Ends the look: a scene change of a window has the video's next
    /// picture go as a key frame ([`ReceiverVideo::window_scene`]).
    pub(crate) fn end(self, video: &mut ReceiverVideo) {
        if let Some(scene) = self.scene {
            video.window_scene(scene, self.now, self.aware.program);
        }
        if let Some((_, list)) = self.look {
            self.aware.rects = list;
        }
    }
}

mod animating;
mod verdict;
pub(crate) use verdict::Verdict;
#[cfg(test)]
mod tests;
