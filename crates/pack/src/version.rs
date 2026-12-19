// SPDX-License-Identifier: MIT
//! Reads the version of a program file.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};

/// The version as Windows Installer uses it: three numbers, each with a limit.
pub fn of(file: &Path) -> Result<String, String> {
    let missing = || format!("{} has no version information", file.display());
    let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the name ends with 0, the buffer is as long as stated and aligned, and the result
    // points into it.
    let version = unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
        let mut data = vec![0u64; size as usize / 8 + 1];
        let data: *mut c_void = data.as_mut_ptr().cast();
        let (mut found, mut length) = (null_mut(), 0);
        let root = [u16::from(b'\\'), 0];
        if size == 0
            || GetFileVersionInfoW(name.as_ptr(), 0, size, data) == 0
            || VerQueryValueW(data, root.as_ptr(), &mut found, &mut length) == 0
            || (length as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return Err(missing());
        }
        found.cast::<VS_FIXEDFILEINFO>().read_unaligned()
    };
    let (major, minor) = (
        version.dwFileVersionMS >> 16,
        version.dwFileVersionMS & 0xffff,
    );
    let (patch, fourth) = (
        version.dwFileVersionLS >> 16,
        version.dwFileVersionLS & 0xffff,
    );
    if major > 255 || minor > 255 || fourth != 0 {
        return Err(format!(
            "{} is version {major}.{minor}.{patch}.{fourth}. Windows Installer only tells apart \
             versions with three numbers, up to 255.255.65535",
            file.display()
        ));
    }
    Ok(format!("{major}.{minor}.{patch}"))
}
