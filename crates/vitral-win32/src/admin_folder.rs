// SPDX-License-Identifier: AGPL-3.0-only
//! A folder that only administrators and the system may change, for what an
//! administrator writes under `%ProgramData%`, where users may also make
//! folders.
//!
//! [`create`] gives a new folder an access list of its own, which inherits
//! nothing from its parent. [`owned_by_administrators`] tells whether an open
//! folder belongs to the Administrators group or to SYSTEM, as one that an
//! elevated program made does, rather than to a user who made it first.

use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::core::HSTRING;
use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    IsWellKnownSid, WinBuiltinAdministratorsSid, WinLocalSystemSid, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;

/// The security descriptor of a folder [`create`] makes, in SDDL.
///
/// The owner is Administrators (`O:BA`). The access list is protected (`P`):
/// SYSTEM and Administrators have full control, and Users may read and list
/// (`0x1200a9`, `FILE_GENERIC_READ | FILE_GENERIC_EXECUTE`), each also on the
/// files and folders within (`OICI`).
const DESCRIPTOR: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";

/// A security descriptor that Windows allocated, freed when dropped.
struct Allocated(PSECURITY_DESCRIPTOR);

impl Drop for Allocated {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by Windows with `LocalAlloc`,
        // as the call that returned it documents, and is freed only here.
        unsafe { LocalFree(Some(HLOCAL(self.0 .0))) };
    }
}

/// Makes the folder `path`, whose parent exists, owned by Administrators
/// with the access list of `DESCRIPTOR`.
///
/// Returns an error of kind `AlreadyExists` where something has that name.
pub fn create(path: &Path) -> io::Result<()> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the string is a NUL-terminated wide string that lives for the
    // call, and `descriptor` is a valid out-parameter.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(DESCRIPTOR),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(io_error)?;
    let descriptor = Allocated(descriptor);
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0 .0,
        bInheritHandle: false.into(),
    };
    // SAFETY: the path is a NUL-terminated wide string that lives for the
    // call, and `attributes` points to a descriptor that `descriptor` keeps
    // alive until the end of this function.
    unsafe { CreateDirectoryW(&HSTRING::from(path.as_os_str()), Some(&attributes)) }
        .map_err(io_error)
}

/// True if the open file or folder `folder` is owned by the Administrators
/// group or by SYSTEM.
///
/// `folder` must have been opened with `READ_CONTROL` access. Returns an
/// error where Windows does not say who owns it.
pub fn owned_by_administrators(folder: &File) -> io::Result<bool> {
    let handle = HANDLE(folder.as_raw_handle());
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `handle` stays open for the call, as `folder` owns it, and
    // `owner` and `descriptor` are valid out-parameters.
    let status = unsafe {
        GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status.0 as i32));
    }
    let descriptor = Allocated(descriptor);
    let is = |kind| {
        // SAFETY: `owner` points into the descriptor, which `descriptor`
        // keeps alive until the end of this function.
        unsafe { IsWellKnownSid(owner, kind) }.as_bool()
    };
    let owned = is(WinBuiltinAdministratorsSid) || is(WinLocalSystemSid);
    drop(descriptor);
    Ok(owned)
}

/// The I/O error of a failed call: a Win32 error code, which `kind` reads,
/// where the call's `HRESULT` holds one (facility 7).
fn io_error(e: windows::core::Error) -> io::Error {
    let code = e.code().0 as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        io::Error::from_raw_os_error((code & 0xFFFF) as i32)
    } else {
        io::Error::other(e)
    }
}
