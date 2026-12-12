// SPDX-License-Identifier: AGPL-3.0-only
//! Windows: what each shows, and composing a window from its surface
//! tree into the pixels of its layer.

use std::sync::Mutex;

use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::compositor::{
    get_parent, with_states, with_surface_tree_upward, SubsurfaceCachedState, SurfaceData,
    TraversalAction, SUBSURFACE_ROLE,
};
use smithay::wayland::shell::xdg::{PopupSurface, SurfaceCachedState, ToplevelSurface};
use vitral_proto::Rect;

/// What a [`Window`] shows.
pub(super) enum Kind {
    Toplevel(ToplevelSurface),
    /// A popup placed at `offset` from the window geometry of `parent`.
    Popup {
        popup: PopupSurface,
        parent: WlSurface,
        offset: (i32, i32),
    },
}

/// One application window or popup, mirrored as a Vitral layer.
pub(super) struct Window {
    pub(super) kind: Kind,
    pub(super) layer: u32,
    /// Position of the window geometry on the output.
    pub(super) x: i32,
    pub(super) y: i32,
    /// Position of the window geometry inside the client's surface.
    pub(super) geo_x: i32,
    pub(super) geo_y: i32,
    /// Pixels of the window geometry (decorations included, shadows excluded).
    pub(super) pixels: Vec<u32>,
    pub(super) width: u32,
    pub(super) height: u32,
    /// Area changed since the last frame, in window coordinates.
    pub(super) damage: Option<Rect>,
    /// Size of the layer the receiver holds, if it has one.
    pub(super) layer_size: Option<(u32, u32)>,
    /// A surface of the window's tree committed since it was last composed.
    pub(super) dirty: bool,
    /// Surfaces of the tree when last composed: identity, position and size.
    pub(super) layout: Vec<Placed>,
}

/// A surface of a window's tree, where it lies.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Placed {
    /// The surface's protocol identity.
    id: u32,
    /// Position relative to the root surface.
    at: (i32, i32),
    size: (u32, u32),
}

/// A window being dragged: its surface, and the pointer and window positions
/// when the drag started.
#[derive(Clone)]
pub(super) struct Move {
    pub(super) surface: WlSurface,
    pub(super) pointer: (f64, f64),
    pub(super) window: (i32, i32),
}

/// The pixels a surface last committed, kept until its tree is composed.
#[derive(Default)]
pub(super) struct SurfaceContent {
    /// Premultiplied ARGB8888, row-major.
    pub(super) pixels: Vec<u32>,
    pub(super) width: u32,
    pub(super) height: u32,
    /// Changed areas since the last composition, in surface coordinates.
    pub(super) damage: Vec<Rect>,
}

pub(super) fn content(states: &SurfaceData) -> std::sync::MutexGuard<'_, SurfaceContent> {
    states
        .data_map
        .insert_if_missing_threadsafe(|| Mutex::new(SurfaceContent::default()));
    let lock = states
        .data_map
        .get::<Mutex<SurfaceContent>>()
        .expect("inserted above");
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Position of a surface relative to its parent: zero except for subsurfaces.
pub(super) fn offset_in_parent(states: &SurfaceData) -> (i32, i32) {
    if states.role == Some(SUBSURFACE_ROLE) {
        let loc = states
            .cached_state
            .get::<SubsurfaceCachedState>()
            .current()
            .location;
        (loc.x, loc.y)
    } else {
        (0, 0)
    }
}

/// The surface at the root of `surface`'s subsurface tree.
pub(super) fn root_of(surface: &WlSurface) -> WlSurface {
    let mut root = surface.clone();
    while let Some(parent) = get_parent(&root) {
        root = parent;
    }
    root
}

/// Draws `src`, ARGB with premultiplied alpha as Wayland clients draw, over
/// `dst`.
pub(super) fn blend_premultiplied(dst: &mut u32, src: u32) {
    let alpha = src >> 24;
    if alpha == 0xff {
        *dst = src;
    } else if alpha != 0 {
        let keep = 255 - alpha;
        let channel = |v: u32, shift: u32| {
            let s = (src >> shift) & 0xff;
            let d = (v >> shift) & 0xff;
            (s + (d * keep + 127) / 255).min(255) << shift
        };
        *dst = channel(*dst, 24) | channel(*dst, 16) | channel(*dst, 8) | channel(*dst, 0);
    }
}

impl Window {
    pub(super) fn surface(&self) -> &WlSurface {
        match &self.kind {
            Kind::Toplevel(t) => t.wl_surface(),
            Kind::Popup { popup, .. } => popup.wl_surface(),
        }
    }

    pub(super) fn is_popup(&self) -> bool {
        matches!(self.kind, Kind::Popup { .. })
    }

    pub(super) fn contains(&self, x: f64, y: f64) -> bool {
        !self.pixels.is_empty()
            && x >= f64::from(self.x)
            && y >= f64::from(self.y)
            && x < f64::from(self.x) + f64::from(self.width)
            && y < f64::from(self.y) + f64::from(self.height)
    }
}

impl Window {
    /// Composes the window from its surface tree: the root surface and its
    /// subsurfaces, cropped to the window geometry, and marks what changed.
    pub(super) fn compose(&mut self) {
        self.dirty = false;
        let root = self.surface().clone();
        let layout = surface_layout(&root);
        let root_id = root.id().protocol_id();
        let Some(root_size) = layout.iter().find(|p| p.id == root_id).map(|p| p.size) else {
            self.pixels.clear();
            (self.width, self.height) = (0, 0);
            self.layout.clear();
            return;
        };
        let geo = window_geometry(&root, root_size);
        let (gw, gh) = (geo.size.w.max(1) as u32, geo.size.h.max(1) as u32);
        (self.geo_x, self.geo_y) = (geo.loc.x, geo.loc.y);

        let resized = (self.width, self.height) != (gw, gh);
        let moved = self.layout != layout;
        let mut canvas = vec![0u32; (gw * gh) as usize];
        let damage = draw_surfaces(&root, (geo.loc.x, geo.loc.y), (gw, gh), &mut canvas);
        // Layers are opaque: the alpha left is the colour over black.
        for p in &mut canvas {
            *p &= 0x00ff_ffff;
        }
        self.pixels = canvas;
        (self.width, self.height) = (gw, gh);
        self.layout = layout;
        let changed = if resized || moved {
            Some(Rect::new(0, 0, gw, gh))
        } else {
            damage
        };
        if let Some(r) = changed {
            self.damage = Some(self.damage.map_or(r, |d| d.union(r)));
        }
    }
}

/// Visits every surface of the tree of `root`, bottom to top, with its
/// position relative to `root`.
fn for_each_surface(root: &WlSurface, mut visit: impl FnMut(&WlSurface, &SurfaceData, (i32, i32))) {
    with_surface_tree_upward(
        root,
        (0, 0),
        |_, states, &(px, py)| {
            let (dx, dy) = offset_in_parent(states);
            TraversalAction::DoChildren((px + dx, py + dy))
        },
        |surface, states, &(px, py)| {
            let (dx, dy) = offset_in_parent(states);
            visit(surface, states, (px + dx, py + dy));
        },
        |_, _, _| true,
    );
}

/// Where each surface with content lies, relative to the root.
fn surface_layout(root: &WlSurface) -> Vec<Placed> {
    let mut layout = Vec::new();
    for_each_surface(root, |surface, states, at| {
        let c = content(states);
        if !c.pixels.is_empty() {
            layout.push(Placed {
                id: surface.id().protocol_id(),
                at,
                size: (c.width, c.height),
            });
        }
    });
    layout
}

/// The window geometry the client set, inside its root surface of `size`;
/// the whole surface if it set none. Client-side shadows lie outside it.
fn window_geometry(root: &WlSurface, (width, height): (u32, u32)) -> Rectangle<i32, Logical> {
    let geometry = with_states(root, |states| {
        states
            .cached_state
            .get::<SurfaceCachedState>()
            .current()
            .geometry
    });
    let full = Rectangle::new((0, 0).into(), (width as i32, height as i32).into());
    geometry.and_then(|g| g.intersection(full)).unwrap_or(full)
}

/// Draws every surface of the tree of `root` into `canvas`, the window
/// geometry at `origin` of `size`, and returns the area the clients marked
/// as damaged.
fn draw_surfaces(
    root: &WlSurface,
    (gx, gy): (i32, i32),
    (gw, gh): (u32, u32),
    canvas: &mut [u32],
) -> Option<Rect> {
    let mut damage: Option<Rect> = None;
    for_each_surface(root, |_, states, (x, y)| {
        let (sx, sy) = (x - gx, y - gy);
        let mut c = content(states);
        for d in std::mem::take(&mut c.damage) {
            let r = (sx + d.x as i32, sy + d.y as i32, d.w as i32, d.h as i32);
            if let Some(r) = clip(r, (gw, gh)) {
                damage = Some(damage.map_or(r, |acc| acc.union(r)));
            }
        }
        let Some(area) = clip((sx, sy, c.width as i32, c.height as i32), (gw, gh)) else {
            return;
        };
        for y in area.y..area.y + area.h {
            let src_y = (y as i32 - sy) as u32;
            let src_x = (area.x as i32 - sx) as u32;
            let src = &c.pixels[(src_y * c.width + src_x) as usize..][..area.w as usize];
            let start = (y * gw + area.x) as usize;
            for (dst, &p) in canvas[start..start + area.w as usize].iter_mut().zip(src) {
                blend_premultiplied(dst, p);
            }
        }
    });
    damage
}

/// The part of rectangle (`x`, `y`, `w`, `h`) inside an area of `size`.
pub(super) fn clip(
    (x, y, w, h): (i32, i32, i32, i32),
    (width, height): (u32, u32),
) -> Option<Rect> {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = x.saturating_add(w).min(width as i32);
    let y1 = y.saturating_add(h).min(height as i32);
    (x1 > x0 && y1 > y0)
        .then(|| Rect::new(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
}
