// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor as Windows shows it: where it is, whether it shows, which
//! cursor it is, and that cursor's picture, at its size or finer.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CopyImage, DestroyCursor, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, HCURSOR,
    HICON, ICONINFO, IMAGE_CURSOR, LR_COPYFROMRESOURCE,
};

use crate::shape::{self, Picture};

/// Larger cursors are not read: the system's largest is 256 pixels.
const LARGEST: u32 = 256;

/// The cursor now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// Where it points, in the desktop's physical pixels when the program
    /// is aware of each monitor's scale.
    pub x: i32,
    pub y: i32,
    pub visible: bool,
    /// Which cursor it is: the same value for the same picture.
    pub shape: usize,
}

/// The cursor now, if the system says.
pub fn state() -> Option<State> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a CURSORINFO with its size set, which is all the
    // call writes to.
    unsafe { GetCursorInfo(&mut info) }.ok()?;
    Some(State {
        x: info.ptScreenPos.x,
        y: info.ptScreenPos.y,
        visible: info.flags.0 & CURSOR_SHOWING.0 != 0 && !info.hCursor.is_invalid(),
        shape: info.hCursor.0 as usize,
    })
}

/// The picture of the cursor `shape` (from [`State::shape`]), if it still
/// exists and can be read.
pub fn picture(shape: usize) -> Option<Picture> {
    read_cursor(HICON::from(HCURSOR(shape as *mut c_void)))
}

/// The picture of the cursor `shape` drawn `density` times as fine (as
/// large, at the same size on screen), with that density: the system's
/// cursors are read again from their files, which hold larger pictures of
/// them, drawn sharp. At their own size, density 1, where they cannot be:
/// a cursor an application made itself, or one too large.
pub fn fine_picture(shape: usize, density: u32) -> Option<(Picture, u32)> {
    let own = picture(shape)?;
    let (width, height) = (own.width * density, own.height * density);
    if density <= 1 || width > LARGEST || height > LARGEST {
        return Some((own, 1));
    }
    let cursor = HANDLE(shape as *mut c_void);
    // SAFETY: the call only reads the handle, and fails if the cursor no
    // longer exists or was not loaded from a file; it returns a new cursor,
    // which the caller destroys.
    let copy = unsafe {
        CopyImage(
            cursor,
            IMAGE_CURSOR,
            width as i32,
            height as i32,
            LR_COPYFROMRESOURCE,
        )
    };
    let Ok(copy) = copy else {
        return Some((own, 1));
    };
    let copy = Copied(HCURSOR(copy.0));
    match read_cursor(HICON::from(copy.0)) {
        Some(fine) if (fine.width, fine.height) == (width, height) => Some((fine, density)),
        _ => Some((own, 1)),
    }
}

/// A cursor this program made, destroyed when dropped.
struct Copied(HCURSOR);

impl Drop for Copied {
    fn drop(&mut self) {
        // SAFETY: the cursor came from CopyImage, which leaves it to the
        // caller, and is destroyed once.
        let _ = unsafe { DestroyCursor(self.0) };
    }
}

/// The picture of `cursor`, if it exists and can be read.
fn read_cursor(cursor: HICON) -> Option<Picture> {
    let mut info = ICONINFO::default();
    // SAFETY: the call only reads the handle, and fails if the cursor no
    // longer exists; `info` is an ICONINFO, which is all it writes to.
    unsafe { GetIconInfo(cursor, &mut info) }.ok()?;
    // The bitmaps are the caller's to delete, whatever happens next.
    let bitmaps = Bitmaps {
        mask: info.hbmMask,
        color: info.hbmColor,
    };
    let screen = Screen::get()?;
    let (width, height) = size(bitmaps.mask)?;
    let pixels = if bitmaps.color.is_invalid() {
        // A monochrome cursor: the mask holds the AND and XOR halves.
        let height = height / 2;
        shape::monochrome(
            width,
            height,
            &read(&screen, bitmaps.mask, width, height * 2)?,
        )?
    } else {
        let color = read(&screen, bitmaps.color, width, height)?;
        shape::color(
            width,
            height,
            &color,
            &read(&screen, bitmaps.mask, width, height)?,
        )?
    };
    let height = pixels.len() as u32 / width.max(1);
    Some(Picture {
        width,
        height,
        hot_x: info.xHotspot.min(width.saturating_sub(1)),
        hot_y: info.yHotspot.min(height.saturating_sub(1)),
        pixels,
    })
}

/// The size of `bitmap`, if it is one of a sensible size.
fn size(bitmap: HBITMAP) -> Option<(u32, u32)> {
    let mut description = BITMAP::default();
    // SAFETY: the handle is a bitmap the system just gave; the call writes
    // at most the given size, that of `description`.
    let written = unsafe {
        GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut description as *mut BITMAP).cast()),
        )
    };
    let width = u32::try_from(description.bmWidth).ok()?;
    let height = description.bmHeight.unsigned_abs();
    (written > 0 && width > 0 && height > 0 && width <= LARGEST && height <= 2 * LARGEST)
        .then_some((width, height))
}

/// The pixels of `bitmap`, `width` by `height`, as 32-bit pixels with the
/// top row first.
fn read(screen: &Screen, bitmap: HBITMAP, width: u32, height: u32) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: i32::try_from(width).ok()?,
            // Negative: the top row first.
            biHeight: -i32::try_from(height).ok()?,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: `pixels` holds `height` rows of `width` 32-bit pixels, exactly
    // what `info` asks the call to write; `info` asks for no color table.
    let rows = unsafe {
        GetDIBits(
            screen.0,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    (u32::try_from(rows).ok() == Some(height)).then_some(pixels)
}

/// The bitmaps of a cursor, deleted when dropped.
struct Bitmaps {
    mask: HBITMAP,
    color: HBITMAP,
}

impl Drop for Bitmaps {
    fn drop(&mut self) {
        for bitmap in [self.mask, self.color] {
            if !bitmap.is_invalid() {
                // SAFETY: the bitmap came from GetIconInfo, which leaves it
                // to the caller, and is deleted once.
                let _ = unsafe { DeleteObject(bitmap.into()) };
            }
        }
    }
}

/// The screen's device context, released when dropped.
struct Screen(HDC);

impl Screen {
    fn get() -> Option<Self> {
        // SAFETY: asks for the screen's context, with no window.
        let dc = unsafe { GetDC(None) };
        (!dc.is_invalid()).then_some(Self(dc))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: the context came from GetDC with no window, and is
        // released once.
        let _ = unsafe { ReleaseDC(None, self.0) };
    }
}
