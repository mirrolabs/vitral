// SPDX-License-Identifier: AGPL-3.0-only
//! Input formatting for GStreamer pipelines: zero-copy in-place parallel NV12
//! directly into a recycled `gst::BufferPool` (skipping CPU `videoconvert` and
//! intermediate frame copies), falling back to `BGRx` + `videoconvert` only
//! for 4:4:4 or encoders that do not take `NV12`.

use gstreamer as gst;
use gstreamer::prelude::*;

use super::PICTURE;
use crate::{nv12, ActiveTiles, EncoderConfig};

/// How XRGB8888 frames enter the GStreamer pipeline.
pub(super) enum Input {
    /// Direct NV12 (`appsrc` → encoder, no `videoconvert`) writing straight
    /// into a recycled GStreamer buffer pool. When the pool hands back the
    /// exact buffer and mapped backing memory from the previous frame
    /// (`last_buf`), masked delta frames update only active tiles in place.
    Nv12 {
        len: usize,
        pool: Option<gst::BufferPool>,
        last_buf: Option<(usize, usize)>,
    },
    /// Fallback `BGRx` → `videoconvert` path (used for 4:4:4 or I420-only encoders).
    Bgrx,
}

impl Drop for Input {
    fn drop(&mut self) {
        if let Self::Nv12 {
            pool: Some(pool), ..
        } = self
        {
            let _ = pool.set_active(false);
        }
    }
}

impl Input {
    /// Chooses direct NV12 for 4:2:0 pipelines whose encoder accepts `NV12`.
    pub(super) fn for_encoder(
        config: &EncoderConfig,
        element: &str,
        format_444: Option<&str>,
    ) -> Self {
        if format_444.is_none() && takes_nv12(element) {
            if let Some(len) = nv12::required_len(config.width as usize, config.height as usize) {
                let caps = gst::Caps::builder("video/x-raw")
                    .field("format", "NV12")
                    .field("width", config.width as i32)
                    .field("height", config.height as i32)
                    .field("colorimetry", "bt709")
                    .build();
                let pool = make_pool(&caps, len);
                return Self::Nv12 {
                    len,
                    pool,
                    last_buf: None,
                };
            }
        }
        Self::Bgrx
    }

    /// Builds the GStreamer pipeline description for this input mode.
    pub(super) fn pipeline(
        &self,
        config: &EncoderConfig,
        element: &str,
        format_444: Option<&str>,
        profile: &str,
        stream_format: &str,
    ) -> String {
        let fps = config.fps.max(1);
        match self {
            Self::Nv12 { .. } => format!(
                "appsrc name=src format=time is-live=true \
                 caps=video/x-raw,format=NV12,width={},height={},framerate={fps}/1,colorimetry=bt709 \
                 ! {element} name=enc ! {profile}{stream_format} \
                 ! appsink name=sink sync=false",
                config.width, config.height,
            ),
            Self::Bgrx => {
                let picture = match format_444 {
                    Some(f) => format!("video/x-raw,format={f}"),
                    None => PICTURE.to_owned(),
                };
                format!(
                    "appsrc name=src format=time is-live=true \
                     caps=video/x-raw,format=BGRx,width={},height={},framerate={fps}/1 \
                     ! videoconvert name=convert ! {picture} ! {element} name=enc ! {profile}{stream_format} \
                     ! appsink name=sink sync=false",
                    config.width, config.height,
                )
            }
        }
    }

    /// Converts/packs `pixels` directly into a timestamped pooled `gst::Buffer`.
    ///
    /// When the buffer pool returns the exact buffer and mapped memory used on
    /// the previous frame (`last_buf`) and an active tile mask covers < 80% of
    /// the grid on a delta frame, only the active tiles are converted in place;
    /// otherwise the full frame is converted straight into the buffer.
    pub(super) fn buffer(
        &mut self,
        config: &EncoderConfig,
        pictures: u64,
        pixels: &[u32],
        keyframe: bool,
        active: Option<ActiveTiles<'_>>,
    ) -> Result<gst::Buffer, String> {
        let (w, h) = (config.width as usize, config.height as usize);
        let size = match self {
            Self::Nv12 { len, .. } => *len,
            Self::Bgrx => pixels.len() * 4,
        };
        let (mut buffer, pooled) = match self.acquire(size) {
            Some(buf) => (buf, true),
            None => (
                gst::Buffer::with_size(size).map_err(|e| e.to_string())?,
                false,
            ),
        };
        let buf_ptr = buffer.as_ptr() as usize;
        let fps = u64::from(config.fps.max(1));
        let b = buffer.get_mut().ok_or_else(|| "buffer".to_owned())?;
        b.set_pts(gst::ClockTime::from_nseconds(
            pictures * 1_000_000_000 / fps,
        ));
        b.set_duration(gst::ClockTime::from_nseconds(1_000_000_000 / fps));
        let mut map = b.map_writable().map_err(|e| e.to_string())?;
        let dst = map
            .get_mut(..size)
            .ok_or_else(|| "short NV12 buffer".to_owned())?;
        match self {
            Self::Nv12 { last_buf, .. } => {
                let key = (buf_ptr, dst.as_ptr() as usize);
                let same_buf = pooled && *last_buf == Some(key);
                let ok = if let Some(mask) =
                    active.filter(|&m| same_buf && !keyframe && nv12::worth_masking(m))
                {
                    nv12::from_xrgb_masked_into(pixels, w, h, mask, dst)
                } else {
                    nv12::from_xrgb_into(pixels, w, h, dst)
                };
                if !ok {
                    *last_buf = None;
                    return Err("NV12 conversion size mismatch".into());
                }
                *last_buf = pooled.then_some(key);
            }
            Self::Bgrx => {
                for (bytes, pixel) in dst.chunks_exact_mut(4).zip(pixels) {
                    bytes.copy_from_slice(&pixel.to_le_bytes());
                }
            }
        }
        drop(map);
        Ok(buffer)
    }

    /// Acquires a reusable pre-faulted buffer from the pool when active.
    fn acquire(&self, min_size: usize) -> Option<gst::Buffer> {
        let Self::Nv12 {
            pool: Some(pool), ..
        } = self
        else {
            return None;
        };
        let buf = pool.acquire_buffer(None).ok()?;
        (buf.size() >= min_size && buf.is_writable() && buf.n_memory() == 1).then_some(buf)
    }
}

/// Creates a GStreamer buffer pool pre-allocating one resident frame buffer
/// (growing automatically if downstream holds more than one simultaneously) so
/// sequential frames reuse the exact same buffer in place with zero page faults.
fn make_pool(caps: &gst::Caps, size: usize) -> Option<gst::BufferPool> {
    let size = u32::try_from(size).ok()?;
    let pool = gst::BufferPool::new();
    let mut config = pool.config();
    config.set_params(Some(caps), size, 1, 0);
    pool.set_config(config).ok()?;
    pool.set_active(true).ok()?;
    Some(pool)
}

/// True if GStreamer element `element` accepts system-memory `NV12` on its sink pad.
fn takes_nv12(element: &str) -> bool {
    let Some(factory) = gst::ElementFactory::find(element) else {
        return false;
    };
    let nv12 = gst::Caps::builder("video/x-raw")
        .field("format", "NV12")
        .build();
    factory
        .static_pad_templates()
        .iter()
        .any(|tpl| tpl.direction() == gst::PadDirection::Sink && tpl.caps().can_intersect(&nv12))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Acceleration;
    use vitral_proto::Codec;

    #[test]
    fn pooled_nv12_reuses_same_buffer_in_place_for_masked_deltas() {
        gst::init().unwrap();
        let (w, h, tile) = (64usize, 32usize, 32usize);
        let len = nv12::required_len(w, h).unwrap();
        let caps = gst::Caps::builder("video/x-raw")
            .field("format", "NV12")
            .field("width", w as i32)
            .field("height", h as i32)
            .field("colorimetry", "bt709")
            .build();
        let mut input = Input::Nv12 {
            len,
            pool: make_pool(&caps, len),
            last_buf: None,
        };
        let cfg = EncoderConfig::new(
            Codec::H264,
            w as u32,
            h as u32,
            60,
            Acceleration::HardwareOnly,
        );
        let base = vec![0x0010_2030u32; w * h];
        let changed = vec![0x00e0_7030u32; w * h];

        let first = input.buffer(&cfg, 0, &base, true, None).unwrap();
        let ptr1 = first.as_ptr() as usize;
        let first_bytes = first.map_readable().unwrap().to_vec();
        drop(first);

        // Next frame reuses the exact same pooled buffer in place, updating only tile 0.
        let shown = [true, false];
        let mask = ActiveTiles {
            tile: tile as u32,
            columns: 2,
            rows: 1,
            shown: &shown,
        };
        let second = input.buffer(&cfg, 1, &changed, false, Some(mask)).unwrap();
        assert_eq!(second.as_ptr() as usize, ptr1);
        let second_bytes = second.map_readable().unwrap().to_vec();

        let mut expected = first_bytes;
        assert!(nv12::from_xrgb_masked_into(
            &changed,
            w,
            h,
            mask,
            &mut expected
        ));
        assert_eq!(second_bytes, expected);
    }
}
