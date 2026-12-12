// SPDX-License-Identifier: AGPL-3.0-only
//! Talks to Vitral's display driver through its device interface: adds and
//! removes its displays, with the requests of [`crate::display_protocol`].
//! Every request is built in this program's memory from values it chose
//! (modes of its own list, identifiers of its own slots), never from what a
//! peer sent.

use std::io;

use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;

use crate::display_protocol::{
    add_request, added, Added, Mode, ADDED_SIZE, INTERFACE, IOCTL_ADD, IOCTL_PROTOCOL,
    IOCTL_REMOVE, IOCTL_REMOVE_ALL, IOCTL_RENDER_ADAPTER, PROTOCOL,
};

fn interface() -> GUID {
    let (data1, data2, data3, data4) = INTERFACE;
    GUID {
        data1,
        data2,
        data3,
        data4,
    }
}

/// The driver, opened; closed when dropped.
pub struct Driver(HANDLE);

// SAFETY: a file handle may be used and closed from any thread.
unsafe impl Send for Driver {}

impl Drop for Driver {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `open` and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Driver {
    /// Opens the driver's interface, and checks that it speaks this
    /// program's protocol. Fails if the driver is not installed or not
    /// working.
    pub fn open() -> io::Result<Self> {
        let guid = interface();
        let mut length = 0u32;
        // SAFETY: `length` and `guid` are locals the call reads and writes.
        let sized = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &mut length,
                &guid,
                PCWSTR::null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if sized != CR_SUCCESS || length <= 1 {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Vitral's display driver is not working",
            ));
        }
        let mut list = vec![0u16; length as usize];
        // SAFETY: the buffer is a local slice of the length the call checks.
        let listed = unsafe {
            CM_Get_Device_Interface_ListW(
                &guid,
                PCWSTR::null(),
                &mut list,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if listed != CR_SUCCESS {
            return Err(io::Error::other("cannot find Vitral's display driver"));
        }
        // The first path of the list, ended by a zero.
        let end = list.iter().position(|&c| c == 0).unwrap_or(list.len());
        let mut path = list[..end].to_vec();
        path.push(0);
        // SAFETY: `path` is a local string ended by a zero; no security
        // attributes and no template are passed.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .map_err(io::Error::from)?;
        let driver = Self(handle);
        let spoken = driver.protocol()?;
        if spoken != PROTOCOL {
            return Err(io::Error::other(format!(
                "Vitral's display driver speaks protocol {spoken}, not {PROTOCOL}: \
                 activate the extra screens again"
            )));
        }
        Ok(driver)
    }

    /// Sends request `code` with `input`, and fills `output`; how many bytes
    /// the driver wrote.
    fn call(&self, code: u32, input: &[u8], output: &mut [u8]) -> io::Result<usize> {
        let mut written = 0u32;
        let input_pointer = (!input.is_empty()).then(|| input.as_ptr().cast());
        let output_pointer = (!output.is_empty()).then(|| output.as_mut_ptr().cast());
        // SAFETY: both buffers are this program's own, of the lengths given,
        // and outlive the call, which is synchronous (no OVERLAPPED).
        unsafe {
            DeviceIoControl(
                self.0,
                code,
                input_pointer,
                input.len() as u32,
                output_pointer,
                output.len() as u32,
                Some(&mut written),
                None,
            )
        }
        .map_err(io::Error::from)?;
        Ok(written as usize)
    }

    /// The protocol the driver speaks.
    pub fn protocol(&self) -> io::Result<u32> {
        let mut answer = [0u8; 4];
        self.call(IOCTL_PROTOCOL, &[], &mut answer)?;
        Ok(u32::from_le_bytes(answer))
    }

    /// Adds display `id` with `mode`, or finds it if it is there already.
    pub fn add(&self, id: &[u8; 16], mode: Mode, name: &str) -> io::Result<Added> {
        let request = add_request(id, mode, name);
        let mut answer = [0u8; ADDED_SIZE];
        let written = self.call(IOCTL_ADD, &request, &mut answer)?;
        added(&answer[..written]).ok_or_else(|| io::Error::other("the driver did not answer"))
    }

    /// Removes display `id`.
    pub fn remove(&self, id: &[u8; 16]) -> io::Result<()> {
        self.call(IOCTL_REMOVE, id, &mut []).map(drop)
    }

    /// Removes every display.
    pub fn remove_all(&self) -> io::Result<()> {
        self.call(IOCTL_REMOVE_ALL, &[], &mut []).map(drop)
    }

    /// Has the displays drawn by the graphics card `adapter` (a LUID's low
    /// and high parts).
    pub fn render_adapter(&self, adapter: (u32, i32)) -> io::Result<()> {
        let mut luid = [0u8; 8];
        luid[..4].copy_from_slice(&adapter.0.to_le_bytes());
        luid[4..].copy_from_slice(&adapter.1.to_le_bytes());
        self.call(IOCTL_RENDER_ADAPTER, &luid, &mut []).map(drop)
    }
}
