// SPDX-License-Identifier: AGPL-3.0-only
//! `wl_shm`: shared-memory buffers.
//!
//! Clients draw into a file they share with the compositor. Instead of mapping
//! that file into memory, which needs `unsafe` code and can crash on a
//! truncated file, the compositor reads the bytes it needs with ordinary
//! positioned reads. A client that lies about the size of its file only
//! produces a read error, never undefined behaviour.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::{Arc, Mutex};

use smithay::reexports::wayland_server::protocol::{wl_buffer, wl_shm, wl_shm_pool};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

/// Registers the `wl_shm` global.
pub fn create_global<D>(dh: &DisplayHandle)
where
    D: GlobalDispatch<wl_shm::WlShm, ()> + 'static,
{
    dh.create_global::<D, wl_shm::WlShm, ()>(1, ());
}

/// A file shared by a client, and the size it declared.
#[derive(Debug)]
pub struct Pool {
    file: File,
    size: usize,
}

/// A rectangle of pixels inside a [`Pool`].
#[derive(Debug, Clone)]
pub struct ShmBuffer {
    pool: Arc<Mutex<Pool>>,
    offset: usize,
    pub width: u32,
    pub height: u32,
    stride: usize,
    /// True for ARGB8888, whose alpha channel is used.
    alpha: bool,
}

impl ShmBuffer {
    /// Reads the buffer as premultiplied ARGB8888 pixels, row-major.
    /// XRGB8888 buffers are opaque.
    pub fn read_pixels(&self) -> std::io::Result<Vec<u32>> {
        let opaque = if self.alpha { 0 } else { 0xff00_0000 };
        let pool = self.pool.lock().map_err(|_| std::io::ErrorKind::Other)?;
        let row_bytes = self.width as usize * 4;
        let mut row = vec![0u8; row_bytes];
        let mut pixels = Vec::with_capacity(self.width as usize * self.height as usize);
        for y in 0..self.height as usize {
            pool.file
                .read_exact_at(&mut row, (self.offset + y * self.stride) as u64)?;
            pixels.extend(
                row.chunks_exact(4)
                    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) | opaque),
            );
        }
        Ok(pixels)
    }
}

/// Finds the shared-memory description of a buffer, if it is one of ours.
pub fn buffer_data(buffer: &wl_buffer::WlBuffer) -> Option<ShmBuffer> {
    buffer.data::<ShmBuffer>().cloned()
}

fn supported(format: WEnum<wl_shm::Format>) -> bool {
    matches!(
        format,
        WEnum::Value(wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888)
    )
}

impl<D> GlobalDispatch<wl_shm::WlShm, (), D> for ShmGlobal
where
    D: GlobalDispatch<wl_shm::WlShm, ()>
        + Dispatch<wl_shm::WlShm, ()>
        + Dispatch<wl_shm_pool::WlShmPool, Arc<Mutex<Pool>>>
        + Dispatch<wl_buffer::WlBuffer, ShmBuffer>
        + 'static,
{
    fn bind(
        _state: &mut D,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<wl_shm::WlShm>,
        _data: &(),
        data_init: &mut DataInit<'_, D>,
    ) {
        let shm = data_init.init(resource, ());
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}

impl<D> Dispatch<wl_shm::WlShm, (), D> for ShmGlobal
where
    D: Dispatch<wl_shm::WlShm, ()> + Dispatch<wl_shm_pool::WlShmPool, Arc<Mutex<Pool>>> + 'static,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        shm: &wl_shm::WlShm,
        request: wl_shm::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            if size <= 0 {
                shm.post_error(wl_shm::Error::InvalidFd, "pool size must be positive");
                return;
            }
            let pool = Pool {
                file: File::from(fd),
                size: size as usize,
            };
            data_init.init(id, Arc::new(Mutex::new(pool)));
        }
    }
}

impl<D> Dispatch<wl_shm_pool::WlShmPool, Arc<Mutex<Pool>>, D> for ShmGlobal
where
    D: Dispatch<wl_shm_pool::WlShmPool, Arc<Mutex<Pool>>>
        + Dispatch<wl_buffer::WlBuffer, ShmBuffer>
        + 'static,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        pool_resource: &wl_shm_pool::WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Arc<Mutex<Pool>>,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer {
                id,
                offset,
                width,
                height,
                stride,
                format,
            } => {
                let size = pool.lock().map(|p| p.size).unwrap_or(0);
                let fits = offset >= 0
                    && width > 0
                    && height > 0
                    && i64::from(stride) >= i64::from(width) * 4
                    && i64::from(offset) + i64::from(stride) * i64::from(height) <= size as i64;
                if !supported(format) {
                    pool_resource.post_error(wl_shm::Error::InvalidFormat, "unsupported format");
                    return;
                }
                if !fits {
                    pool_resource.post_error(
                        wl_shm::Error::InvalidStride,
                        "buffer does not fit in the pool",
                    );
                    return;
                }
                data_init.init(
                    id,
                    ShmBuffer {
                        pool: Arc::clone(pool),
                        offset: offset as usize,
                        width: width as u32,
                        height: height as u32,
                        stride: stride as usize,
                        alpha: format == WEnum::Value(wl_shm::Format::Argb8888),
                    },
                );
            }
            wl_shm_pool::Request::Resize { size } => {
                if let Ok(mut p) = pool.lock() {
                    if size as i64 >= p.size as i64 {
                        p.size = size as usize;
                    } else {
                        pool_resource.post_error(wl_shm::Error::InvalidFd, "pools can only grow");
                    }
                }
            }
            _ => {}
        }
    }
}

impl<D> Dispatch<wl_buffer::WlBuffer, ShmBuffer, D> for ShmGlobal
where
    D: Dispatch<wl_buffer::WlBuffer, ShmBuffer> + 'static,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        _buffer: &wl_buffer::WlBuffer,
        _request: wl_buffer::Request,
        _data: &ShmBuffer,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, D>,
    ) {
    }
}

/// Type that carries the `wl_shm` protocol implementation.
pub struct ShmGlobal;

/// Forwards the `wl_shm` objects of `$ty` to [`ShmGlobal`].
#[macro_export]
macro_rules! delegate_vitral_shm {
    ($ty: ty) => {
        smithay::reexports::wayland_server::delegate_global_dispatch!($ty: [
            smithay::reexports::wayland_server::protocol::wl_shm::WlShm: ()
        ] => $crate::shm::ShmGlobal);
        smithay::reexports::wayland_server::delegate_dispatch!($ty: [
            smithay::reexports::wayland_server::protocol::wl_shm::WlShm: ()
        ] => $crate::shm::ShmGlobal);
        smithay::reexports::wayland_server::delegate_dispatch!($ty: [
            smithay::reexports::wayland_server::protocol::wl_shm_pool::WlShmPool:
                std::sync::Arc<std::sync::Mutex<$crate::shm::Pool>>
        ] => $crate::shm::ShmGlobal);
        smithay::reexports::wayland_server::delegate_dispatch!($ty: [
            smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer: $crate::shm::ShmBuffer
        ] => $crate::shm::ShmGlobal);
    };
}
