// SPDX-License-Identifier: AGPL-3.0-only
//! Pictures handed to an encoder or a decoder, and what it hands back, as
//! Media Foundation samples in memory.

use std::ptr::null_mut;

use windows::core::{IUnknown, Interface};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFMediaBuffer, IMFSample, MFCreateMemoryBuffer, MFCreateSample,
    MFSampleExtension_CleanPoint,
};

type Result<T> = std::result::Result<T, String>;

/// Maximum resident input `(IMFSample, IMFMediaBuffer)` pairs retained per encoder.
const MAX_INPUT_POOL: usize = 4;

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// Reads the current COM reference count of a live in-process object by adding
/// and immediately releasing one reference.
fn refcount(unk: &IUnknown) -> u32 {
    let raw = unk.as_raw();
    let vtbl = unk.vtable();
    // SAFETY: `unk` is a live COM interface; `AddRef` increments its count
    // before the matching `Release` below restores it.
    let _ = unsafe { (vtbl.AddRef)(raw) };
    // SAFETY: releases the temporary reference taken immediately above and
    // returns the restored reference count.
    unsafe { (vtbl.Release)(raw) }
}

/// A buffer of `capacity` bytes in memory.
fn buffer(capacity: usize) -> Result<IMFMediaBuffer> {
    let capacity = u32::try_from(capacity).map_err(|_| String::from("a picture too large"))?;
    // SAFETY: makes a buffer of the given size.
    unsafe { MFCreateMemoryBuffer(capacity) }.map_err(failed("a buffer"))
}

/// Reusable pool of resident Media Foundation input samples and buffers.
///
/// Large frames (such as 2560x1600 NV12 at 6.14 MB) exceed the Windows heap
/// threshold so each fresh `MFCreateMemoryBuffer` backs its memory with
/// `VirtualAlloc`, causing ~1,500 kernel page faults and cross-core TLB
/// shootdowns per frame. Reusing slots whose COM reference counts prove the
/// encoder has released both sample and buffer keeps pages resident.
#[derive(Default)]
pub(super) struct InputPool {
    capacity: usize,
    slots: Vec<(IMFSample, IMFMediaBuffer)>,
    /// Index of the slot whose resident NV12 bytes match the last frame handed
    /// to the encoder, enabling zero-copy in-place masked tile updates.
    last_valid_slot: Option<usize>,
}

impl InputPool {
    /// Returns a sample and buffer of `len` bytes that are uniquely owned by
    /// this pool, preferring `last_valid_slot` so masked frames can update
    /// active tiles directly in place without an extra full-frame memcpy.
    fn acquire(&mut self, len: usize) -> Result<(Option<usize>, IMFSample, IMFMediaBuffer)> {
        if self.capacity != len {
            self.slots.clear();
            self.last_valid_slot = None;
            self.capacity = len;
        }
        let check = |idx: usize,
                     slots: &[(IMFSample, IMFMediaBuffer)]|
         -> Option<(IMFSample, IMFMediaBuffer)> {
            let (sample, memory) = slots.get(idx)?;
            // While idle in the pool, `sample` is owned only by `self.slots`
            // (refcount 1) and `memory` is owned only by `sample` + `self.slots`
            // (refcount 2). Any higher count means the MFT still holds a ref.
            if refcount(sample.into()) == 1 && refcount(memory.into()) == 2 {
                // SAFETY: `sample` is uniquely owned here; clearing attributes
                // discards any metadata a previous encode attached.
                let _ = unsafe { sample.DeleteAllItems() };
                Some((sample.clone(), memory.clone()))
            } else {
                None
            }
        };
        if let Some(idx) = self.last_valid_slot {
            if let Some((sample, memory)) = check(idx, &self.slots) {
                return Ok((Some(idx), sample, memory));
            }
        }
        for idx in 0..self.slots.len() {
            if Some(idx) == self.last_valid_slot {
                continue;
            }
            if let Some((sample, memory)) = check(idx, &self.slots) {
                return Ok((Some(idx), sample, memory));
            }
        }
        let memory = buffer(len)?;
        // SAFETY: makes an empty sample.
        let sample = unsafe { MFCreateSample() }.map_err(failed("a sample"))?;
        // SAFETY: adds a valid buffer to the sample.
        unsafe { sample.AddBuffer(&memory) }.map_err(failed("a sample"))?;
        let slot_idx = if self.slots.len() < MAX_INPUT_POOL {
            let idx = self.slots.len();
            self.slots.push((sample.clone(), memory.clone()));
            Some(idx)
        } else {
            None
        };
        Ok((slot_idx, sample, memory))
    }

    /// Fills a pooled sample with `bytes` at `time` for `duration` (100 ns units).
    pub(super) fn picture(&mut self, bytes: &[u8], time: i64, duration: i64) -> Result<IMFSample> {
        self.last_valid_slot = None;
        let (_, sample, memory) = self.acquire(bytes.len())?;
        write_buffer(&memory, bytes.len(), |space| {
            space.copy_from_slice(bytes);
            true
        })?;
        stamp(&sample, time, duration)?;
        Ok(sample)
    }

    /// Converts XRGB8888 `pixels` using an optional active-tile skip mask
    /// directly into a resident Media Foundation input buffer. When reusing the
    /// slot that holds the previous frame's NV12 bytes on a delta frame under
    /// 80% coverage, only active tiles are converted in place (zero extra
    /// 6+ MB cache buffer or memcpy); keyframes or newly allocated slots
    /// convert the full frame directly into the buffer.
    pub(super) fn picture_xrgb_masked(
        &mut self,
        pixels: &[u32],
        (width, height): (usize, usize),
        keyframe: bool,
        mask: Option<crate::nv12::TileMask<'_>>,
        (time, duration): (i64, i64),
    ) -> Result<IMFSample> {
        let total = crate::nv12::required_len(width, height)
            .ok_or_else(|| String::from("bad picture size"))?;
        let partial = !keyframe
            && mask.is_some_and(|m| m.shown.iter().filter(|&&s| s).count() * 5 < m.shown.len() * 4);
        let (slot_idx, sample, memory) = self.acquire(total)?;
        let can_mask = partial && slot_idx.is_some() && slot_idx == self.last_valid_slot;
        let write = match (can_mask, mask) {
            (true, Some(mask)) => write_buffer(&memory, total, |space| {
                crate::nv12::from_xrgb_masked_into(pixels, width, height, mask, space)
            }),
            _ => write_buffer(&memory, total, |space| {
                crate::nv12::from_xrgb_into(pixels, width, height, space)
            }),
        };
        if let Err(e) = write {
            self.last_valid_slot = None;
            return Err(e);
        }
        self.last_valid_slot = slot_idx;
        stamp(&sample, time, duration)?;
        Ok(sample)
    }
}

/// Locks `memory`, lets `fill` write `len` bytes into it, unlocks, and sets its
/// current length to `len`.
fn write_buffer(
    memory: &IMFMediaBuffer,
    len: usize,
    fill: impl FnOnce(&mut [u8]) -> bool,
) -> Result<()> {
    let mut start: *mut u8 = null_mut();
    let mut capacity = 0u32;
    // SAFETY: the out-pointers are valid locals; the buffer stays locked
    // until the unlock below.
    unsafe { memory.Lock(&mut start, Some(&mut capacity), None) }.map_err(failed("a buffer"))?;
    if start.is_null() || (capacity as usize) < len {
        // SAFETY: the buffer was locked above.
        let _ = unsafe { memory.Unlock() };
        return Err(String::from("a buffer too small"));
    }
    // SAFETY: the locked buffer has `capacity` writable bytes at `start`,
    // at least `len`, and is uniquely owned while locked.
    let space = unsafe { std::slice::from_raw_parts_mut(start, len) };
    let ok = fill(space);
    // SAFETY: the buffer was locked above, and `space` is not used again.
    let unlocked = unsafe { memory.Unlock() };
    if !ok {
        return Err(String::from("wrong picture size"));
    }
    unlocked.map_err(failed("a buffer"))?;
    // SAFETY: `len` is within the buffer's capacity.
    unsafe { memory.SetCurrentLength(len as u32) }.map_err(failed("a buffer"))?;
    Ok(())
}

fn stamp(sample: &IMFSample, time: i64, duration: i64) -> Result<()> {
    // SAFETY: sets the sample's time.
    unsafe { sample.SetSampleTime(time) }.map_err(failed("a sample"))?;
    // SAFETY: sets the sample's duration.
    unsafe { sample.SetSampleDuration(duration) }.map_err(failed("a sample"))?;
    Ok(())
}

/// A sample holding `bytes`, at `time` for `duration`, in 100 ns units.
pub(super) fn picture(bytes: &[u8], time: i64, duration: i64) -> Result<IMFSample> {
    let memory = buffer(bytes.len())?;
    write_buffer(&memory, bytes.len(), |space| {
        space.copy_from_slice(bytes);
        true
    })?;
    // SAFETY: makes an empty sample.
    let sample = unsafe { MFCreateSample() }.map_err(failed("a sample"))?;
    // SAFETY: adds a valid buffer to the sample.
    unsafe { sample.AddBuffer(&memory) }.map_err(failed("a sample"))?;
    stamp(&sample, time, duration)?;
    Ok(sample)
}

/// Resets the first buffer of a reusable output `sample` to zero length.
pub(super) fn reset(sample: &IMFSample) -> Result<()> {
    // SAFETY: retrieves buffer 0 of a sample created with one buffer.
    let memory = unsafe { sample.GetBufferByIndex(0) }.map_err(failed("a buffer"))?;
    // SAFETY: zero is always within the buffer's capacity.
    unsafe { memory.SetCurrentLength(0) }.map_err(failed("a buffer"))?;
    Ok(())
}

/// Marks a sample as a picture a decoder can start from.
pub(super) fn set_clean(sample: &IMFSample) -> Result<()> {
    // SAFETY: sets one value of the sample's attributes.
    unsafe { sample.SetUINT32(&MFSampleExtension_CleanPoint, 1) }.map_err(failed("a sample"))
}

/// An empty sample of `capacity` bytes, for an encoder or a decoder that
/// does not provide its own.
pub(super) fn space(capacity: usize) -> Result<IMFSample> {
    let memory = buffer(capacity)?;
    // SAFETY: makes an empty sample.
    let sample = unsafe { MFCreateSample() }.map_err(failed("a sample"))?;
    // SAFETY: adds a valid buffer to the sample.
    unsafe { sample.AddBuffer(&memory) }.map_err(failed("a sample"))?;
    Ok(sample)
}

/// The bytes of a coded sample, and whether the encoder marked it as a
/// picture a decoder can start from.
pub(super) fn coded(sample: &IMFSample) -> Result<(bool, Vec<u8>)> {
    // SAFETY: reads one value of the sample's attributes.
    let clean = unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint) }.is_ok_and(|v| v != 0);
    let (bytes, _) = contents(sample).map_err(|e| format!("a coded picture: {e}"))?;
    Ok((clean, bytes))
}

/// The bytes of a sample's buffers, joined; and whether they were a
/// picture's buffer of two dimensions, which then come as rows without
/// padding, each as long as the picture is wide.
pub(super) fn contents(sample: &IMFSample) -> Result<(Vec<u8>, bool)> {
    // SAFETY: joins the sample's buffers into one, which it returns.
    let memory = unsafe { sample.ConvertToContiguousBuffer() }.map_err(failed("a buffer"))?;
    let rows = memory.cast::<IMF2DBuffer>().is_ok();
    let mut start: *mut u8 = null_mut();
    let mut length = 0u32;
    // SAFETY: the out-pointers are valid locals; the buffer stays locked
    // until the unlock below.
    unsafe { memory.Lock(&mut start, None, Some(&mut length)) }.map_err(failed("a buffer"))?;
    let bytes = if start.is_null() {
        Vec::new()
    } else {
        // SAFETY: the locked buffer holds `length` valid bytes at `start`.
        unsafe { std::slice::from_raw_parts(start, length as usize) }.to_vec()
    };
    // SAFETY: the buffer was locked above, and its bytes were copied.
    unsafe { memory.Unlock() }.map_err(failed("a buffer"))?;
    Ok((bytes, rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer_ptr(sample: &IMFSample) -> *mut std::ffi::c_void {
        // SAFETY: sample was created with one buffer at index 0.
        let mem = unsafe { sample.GetBufferByIndex(0) }.expect("buffer 0");
        mem.as_raw()
    }

    #[test]
    fn input_pool_reuses_released_buffer_and_allocates_when_held() {
        assert!(super::super::setup::start_media_foundation());
        let mut pool = InputPool::default();
        let data = vec![0x5au8; 4096];

        let first = pool.picture(&data, 0, 166_667).expect("first");
        let ptr1 = buffer_ptr(&first);
        // While `first` is still held by a consumer, pool allocates a second slot.
        let second = pool.picture(&data, 166_667, 166_667).expect("second");
        let ptr2 = buffer_ptr(&second);
        assert_ne!(ptr1, ptr2);
        assert_eq!(pool.slots.len(), 2);

        // Once `first` is dropped, its warm resident buffer is reused.
        drop(first);
        let third = pool.picture(&data, 333_334, 166_667).expect("third");
        assert_eq!(buffer_ptr(&third), ptr1);
        assert_eq!(pool.slots.len(), 2);

        // Resizing drops old slots cleanly.
        let bigger = pool
            .picture(&vec![0x11u8; 8192], 500_000, 166_667)
            .expect("bigger");
        assert_eq!(pool.slots.len(), 1);
        assert_eq!(contents(&bigger).expect("contents").0.len(), 8192);
    }

    #[test]
    fn input_pool_masked_matches_full_and_partial_nv12() {
        assert!(super::super::setup::start_media_foundation());
        let mut pool = InputPool::default();
        let (w, h) = (64, 32);
        let base = vec![0x0010_2030u32; w * h];
        let changed = vec![0x00f0_8040u32; w * h];
        let mut expected_base = Vec::new();
        let mut expected_changed = Vec::new();
        assert!(crate::nv12::from_xrgb(&base, w, h, &mut expected_base));
        assert!(crate::nv12::from_xrgb(
            &changed,
            w,
            h,
            &mut expected_changed
        ));

        // Keyframe writes full NV12 directly into slot 0.
        let key = pool
            .picture_xrgb_masked(&base, (w, h), true, None, (0, 166_667))
            .expect("key");
        let ptr0 = buffer_ptr(&key);
        assert_eq!(pool.last_valid_slot, Some(0));
        assert_eq!(contents(&key).expect("key bytes").0, expected_base);
        drop(key);

        // Partial delta reuses slot 0 in place, updating only active tile 0.
        let shown = [true, false];
        let mask = crate::nv12::TileMask {
            tile: 32,
            columns: 2,
            rows: 1,
            shown: &shown,
        };
        let partial = pool
            .picture_xrgb_masked(&changed, (w, h), false, Some(mask), (166_667, 166_667))
            .expect("partial");
        assert_eq!(buffer_ptr(&partial), ptr0);
        let mut expected_partial = expected_base.clone();
        assert!(crate::nv12::from_xrgb_masked_into(
            &changed,
            w,
            h,
            mask,
            &mut expected_partial
        ));
        assert_eq!(
            contents(&partial).expect("partial bytes").0,
            expected_partial
        );

        // While slot 0 is still held, a partial delta allocates slot 1 and
        // converts the full frame so inactive tiles never contain zeros.
        let second_slot = pool
            .picture_xrgb_masked(&changed, (w, h), false, Some(mask), (333_334, 166_667))
            .expect("second slot");
        assert_ne!(buffer_ptr(&second_slot), ptr0);
        assert_eq!(pool.last_valid_slot, Some(1));
        assert_eq!(
            contents(&second_slot).expect("full bytes").0,
            expected_changed
        );
    }
}
