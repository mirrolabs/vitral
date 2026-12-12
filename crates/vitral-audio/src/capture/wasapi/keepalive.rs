// SPDX-License-Identifier: AGPL-3.0-only
//! Silent shared-mode render stream used as a fallback keepalive when
//! capturing from a hardware endpoint's device loopback on older Windows
//! builds where process loopback is unavailable.
//!
//! Some WaveRT audio drivers (notably Realtek codecs) stall or drop
//! loopback periods unless an active shared-mode render stream holds the
//! engine running. Feeding digital zero PCM keeps the mixer clocked without
//! affecting audible output.

use wasapi::{AudioClient, AudioRenderClient, Device, Direction, StreamMode};

use crate::Result;

/// A started shared-mode render client fed with digital zero PCM.
///
/// [`Drop`] stops the stream before releasing the COM interfaces.
pub(super) struct SilentRender {
    render: AudioRenderClient,
    client: AudioClient,
    buf_frames: usize,
    block_align: usize,
    zeros: Vec<u8>,
}

impl SilentRender {
    /// Opens and starts a silent shared-mode render stream on `device`
    /// using the endpoint's native mix format and at least `buffer_hns`
    /// (in 100 ns units) of buffer headroom.
    pub(super) fn open(device: &Device, buffer_hns: i64) -> Result<Self> {
        let mut client = device.get_iaudioclient()?;
        let mix = client.get_mixformat()?;
        let (period, _) = client.get_device_period()?;
        let mode = StreamMode::PollingShared {
            autoconvert: false,
            buffer_duration_hns: period.max(buffer_hns),
        };
        client.initialize_client(&mix, Direction::Render, mode, None)?;
        let buf_frames = client.get_buffer_size()? as usize;
        let block_align = mix.get_blockalign() as usize;
        let total_bytes = buf_frames.checked_mul(block_align).unwrap_or(0);
        if buf_frames == 0 || total_bytes == 0 {
            return Err("silent keepalive endpoint reported zero buffer geometry".into());
        }
        let render = client.get_audiorenderclient()?;
        let zeros = vec![0u8; total_bytes];
        // Pre-fill with literal zero PCM (without AUDCLNT_BUFFERFLAGS_SILENT,
        // which allows the audio engine to skip mixing the stream).
        render.write_to_device(&zeros, None)?;
        client.start_stream()?;
        Ok(Self {
            render,
            client,
            buf_frames,
            block_align,
            zeros,
        })
    }

    /// Tops up any frames consumed since the last wakeup with digital zero.
    /// Errors are ignored because the keepalive is best-effort and the
    /// loopback capture detects device invalidation directly.
    pub(super) fn refill(&self) {
        let Ok(padding) = self.client.get_current_padding() else {
            return;
        };
        let bytes = silent_bytes_to_write(self.buf_frames, padding as usize, self.block_align);
        if bytes == 0 {
            return;
        }
        if let Some(slice) = self.zeros.get(..bytes) {
            let _ = self.render.write_to_device(slice, None);
        }
    }
}

impl Drop for SilentRender {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

/// Number of zero bytes to write into a render buffer of `buf_frames` frames
/// with `block_align` bytes per frame given WASAPI's current `padding`.
fn silent_bytes_to_write(buf_frames: usize, padding: usize, block_align: usize) -> usize {
    buf_frames
        .saturating_sub(padding)
        .saturating_mul(block_align)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_bytes_to_write_tracks_free_render_space() {
        assert_eq!(silent_bytes_to_write(4800, 0, 8), 38_400);
        assert_eq!(silent_bytes_to_write(4800, 4320, 8), 3_840);
        assert_eq!(silent_bytes_to_write(4800, 4800, 8), 0);
        // Oversized padding reported by a buggy driver never underflows.
        assert_eq!(silent_bytes_to_write(4800, 5000, 8), 0);
        assert_eq!(silent_bytes_to_write(4800, 1000, 0), 0);
    }

    #[test]
    #[ignore = "reads 2 s from the live Windows loopback"]
    fn live_loopback_runs_continuously_without_breaks() {
        use crate::capture::{wasapi::Loopback, Capture};
        use crate::frames::Framer;
        use std::time::{Duration, Instant};

        let mut cap = Loopback::open().expect("open live loopback");
        let mut framer = Framer::default();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut chunks = 0u64;
        let mut discontinuities = 0u64;
        while Instant::now() < deadline {
            let chunk = cap.next().expect("read chunk").expect("stream active");
            chunks += 1;
            if chunk.discontinuity {
                discontinuities += 1;
            }
            framer.push(chunk, Instant::now());
        }
        eprintln!(
            "live loopback ({}): chunks={chunks}, discontinuities={discontinuities}, placed={}, late={}",
            cap.name(),
            framer.stats.placed,
            framer.stats.late
        );
        assert!(chunks >= 150, "expected >=150 chunks in 2s, got {chunks}");
        assert!(
            discontinuities <= 1,
            "expected <=1 initial discontinuity, got {discontinuities}"
        );
        assert_eq!(framer.stats.placed, 0);
    }
}
