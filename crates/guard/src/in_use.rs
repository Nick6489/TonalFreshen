// SPDX-License-Identifier: MIT
//! Finds the programs that use a file, whatever they are called.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr::null;
use windows_sys::Win32::Foundation::{
    ERROR_LOCK_VIOLATION, ERROR_MORE_DATA, ERROR_SHARING_VIOLATION, ERROR_SUCCESS,
    ERROR_USER_MAPPED_FILE,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};

/// The names of the programs that use any of the files. Empty if all are free.
pub fn users(files: &[&Path]) -> Vec<String> {
    if files.is_empty() {
        return Vec::new();
    }
    let mut all = known_users(files).unwrap_or_default();
    if all.is_empty() {
        // Restart Manager does not see everything, such as programs on other computers
        for file in files.iter().filter(|file| is_locked(file)) {
            all.push(format!("an unknown program, which uses {}", file.display()));
        }
    }
    all
}

/// Asks Restart Manager. It is only asked here, never told to close anything.
fn known_users(files: &[&Path]) -> Option<Vec<String>> {
    let names: Vec<Vec<u16>> = files
        .iter()
        .map(|f| f.as_os_str().encode_wide().chain([0]).collect())
        .collect();
    let names: Vec<*const u16> = names.iter().map(|n| n.as_ptr()).collect();
    let mut session = 0;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    // SAFETY: the key has the documented length.
    if unsafe { RmStartSession(&mut session, 0, key.as_mut_ptr()) } != ERROR_SUCCESS {
        return None;
    }
    let mut list: Vec<RM_PROCESS_INFO> = Vec::new();
    // SAFETY: the names end with 0 and live until the end, and the list is as long as stated.
    let result = unsafe {
        let mut result = RmRegisterResources(
            session,
            names.len() as u32,
            names.as_ptr(),
            0,
            null(),
            0,
            null(),
        );
        // programs may start meanwhile, so the size is asked for a few times
        for _ in 0..5 {
            if result != ERROR_SUCCESS && result != ERROR_MORE_DATA {
                break;
            }
            let (mut needed, mut count, mut reasons) = (0, list.len() as u32, 0);
            result = RmGetList(
                session,
                &mut needed,
                &mut count,
                list.as_mut_ptr(),
                &mut reasons,
            );
            if result != ERROR_MORE_DATA {
                list.truncate(count as usize);
                break;
            }
            list.resize(needed as usize, RM_PROCESS_INFO::default());
        }
        RmEndSession(session);
        result
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let mut all = Vec::new();
    for process in &list {
        let name = &process.strAppName;
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        let name = String::from_utf16_lossy(&name[..end]);
        all.push(format!("{name} (process {})", process.Process.dwProcessId));
    }
    Some(all)
}

/// Whether the file cannot be replaced at the moment. Without the right to write it, this says no.
fn is_locked(file: &Path) -> bool {
    let result = std::fs::OpenOptions::new()
        .access_mode(FILE_GENERIC_WRITE | DELETE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(file);
    let code = result
        .err()
        .as_ref()
        .and_then(io::Error::raw_os_error)
        .unwrap_or(0) as u32;
    [
        ERROR_SHARING_VIOLATION,
        ERROR_LOCK_VIOLATION,
        ERROR_USER_MAPPED_FILE,
    ]
    .contains(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_file_names_this_program() {
        let path = std::env::temp_dir().join(format!("freshen-in-use-{}", std::process::id()));
        std::fs::write(&path, "x").unwrap();
        assert!(users(&[&path]).is_empty());
        let open = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        let users_now = users(&[&path]);
        let id = std::process::id().to_string();
        assert!(
            users_now.len() == 1 && users_now[0].contains(&id),
            "{users_now:?}"
        );
        assert!(is_locked(&path));
        drop(open);
        assert!(users(&[&path]).is_empty());
        std::fs::remove_file(path).unwrap();
    }
}
