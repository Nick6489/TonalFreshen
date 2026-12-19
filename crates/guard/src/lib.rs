// SPDX-License-Identifier: MIT
//! Custom actions for Windows Installer.
//!
//! Without them, a silent installation would replace plugins that a host has loaded at the next
//! restart of Windows, and leave a mix of versions until then. These actions stop it instead.
#![allow(non_snake_case)]

pub mod in_use;

use freshen_jaws::owned;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::Foundation::{
    ERROR_INSTALL_FAILURE, ERROR_INSTALL_USEREXIT, ERROR_SUCCESS,
};
use windows_sys::Win32::System::ApplicationInstallationAndServicing::{
    INSTALLMESSAGE_ERROR, INSTALLMESSAGE_INFO, MSIHANDLE, MSIRUNMODE_COMMIT, MSIRUNMODE_ROLLBACK,
    MSIRUNMODE_SCHEDULED, MsiCloseHandle, MsiCreateRecord, MsiGetMode, MsiGetPropertyW,
    MsiProcessMessage, MsiRecordSetStringW, MsiSetPropertyW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IDCANCEL, IDRETRY, MB_ICONWARNING, MB_RETRYCANCEL, MessageBoxW,
};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct Session(MSIHANDLE);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

impl Session {
    fn get(&self, name: &str) -> String {
        let name = wide(name);
        let mut text = vec![0u16; 256];
        loop {
            let mut size = text.len() as u32;
            // SAFETY: the name ends with 0, and the buffer is as long as stated.
            let result =
                unsafe { MsiGetPropertyW(self.0, name.as_ptr(), text.as_mut_ptr(), &mut size) };
            if result == ERROR_SUCCESS {
                return String::from_utf16_lossy(&text[..size as usize]);
            }
            if (size as usize) < text.len() {
                return String::new();
            }
            text.resize(size as usize + 1, 0);
        }
    }

    fn set(&self, name: &str, value: &str) {
        let (name, value) = (wide(name), wide(value));
        // SAFETY: both texts end with 0.
        unsafe { MsiSetPropertyW(self.0, name.as_ptr(), value.as_ptr()) };
    }

    /// Sends a message to the log, or to the user and the log.
    fn message(&self, kind: i32, text: &str) -> i32 {
        let (format, text) = (wide("[1]"), wide(text));
        // SAFETY: the texts end with 0, and the record is closed once.
        unsafe {
            let record = MsiCreateRecord(1);
            MsiRecordSetStringW(record, 0, format.as_ptr());
            MsiRecordSetStringW(record, 1, text.as_ptr());
            let answer = MsiProcessMessage(self.0, kind, record);
            MsiCloseHandle(record);
            answer
        }
    }

    fn log(&self, text: &str) {
        for line in text.lines() {
            self.message(INSTALLMESSAGE_INFO, &format!("Tonal Freshen: {line}"));
        }
    }

    /// What the action works on. A deferred one gets its own property only.
    fn data(&self, name: &str) -> String {
        // SAFETY: has no conditions.
        let is_deferred = [MSIRUNMODE_SCHEDULED, MSIRUNMODE_ROLLBACK, MSIRUNMODE_COMMIT]
            .iter()
            .any(|mode| unsafe { MsiGetMode(self.0, *mode) } != 0);
        self.get(if is_deferred {
            "CustomActionData"
        } else {
            name
        })
    }
}

/// A panic must not reach Windows Installer. It counts as a failure.
fn run(handle: MSIHANDLE, action: impl FnOnce(&Session) -> u32) -> u32 {
    let session = Session(handle);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| action(&session)))
        .unwrap_or(ERROR_INSTALL_FAILURE)
}

fn busy_text(users: &[String]) -> String {
    format!(
        "Files that have to be replaced or removed are in use by:\n\n{}\n\n\
         Save your work there and close it. Then choose Retry. No program is closed for you.",
        users.join("\n")
    )
}

/// Before anything changes: stops if files are in use. Runs as the user and again with all rights.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenCheck(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        let data = session.data("FRESHEN_FILES");
        loop {
            let users = in_use::users(&paths(&data));
            if users.is_empty() {
                return ERROR_SUCCESS;
            }
            let kind = INSTALLMESSAGE_ERROR | MB_RETRYCANCEL as i32 | MB_ICONWARNING as i32;
            match session.message(kind, &busy_text(&users)) {
                IDRETRY => {}
                IDCANCEL => return ERROR_INSTALL_USEREXIT,
                // nobody is there to ask
                _ => return ERROR_INSTALL_FAILURE,
            }
        }
    })
}

/// The same from a button of a dialog, where messages of Windows Installer are not possible. A
/// message box also reads better. `FRESHEN_BUSY` says whether to stay in the dialog.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenCheckWindow(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        session.set("FRESHEN_BUSY", "");
        let files = session.get("FRESHEN_FILES");
        loop {
            let users = in_use::users(&paths(&files));
            if users.is_empty() {
                return ERROR_SUCCESS;
            }
            let text = wide(&busy_text(&users));
            let title = wide(&format!("{} is in use", session.get("ProductName")));
            // SAFETY: both texts end with 0.
            let answer = unsafe {
                let kind = MB_RETRYCANCEL | MB_ICONWARNING;
                MessageBoxW(GetForegroundWindow(), text.as_ptr(), title.as_ptr(), kind)
            };
            if answer != IDRETRY {
                session.set("FRESHEN_BUSY", "1");
                return ERROR_SUCCESS;
            }
        }
    })
}

/// Before the installation counts as done: every program file must have the new content now, not
/// after a restart. Otherwise everything goes back to the old version.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenVerify(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        for entry in session.data("FRESHEN_VERIFY").split('|') {
            let Some((file, expected)) = entry.split_once('*') else {
                continue;
            };
            let is_right = std::fs::read(file)
                .is_ok_and(|content| owned::hash(&content).starts_with(expected));
            if expected.is_empty() || !is_right {
                let text = format!(
                    "{file} could not be replaced. The installation is taken back, so that all \
                     parts keep the same version. Close all programs that use it and try again."
                );
                session.message(INSTALLMESSAGE_ERROR, &text);
                return ERROR_INSTALL_FAILURE;
            }
        }
        ERROR_SUCCESS
    })
}

fn user_key(session: &Session) -> String {
    format!(r"Software\Tonal Freshen\{}", session.get("FRESHEN_ID"))
}

/// For the dialogs: whether JAWS is there, and what the user chose the last time.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenDetect(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        let has_scripts = session.get("FRESHEN_HAS_SCRIPTS") == "yes";
        let versions: Vec<String> = freshen_jaws::installations()
            .into_iter()
            .map(|i| i.version)
            .filter(|_| has_scripts)
            .collect();
        session.set("FRESHEN_JAWS_FOUND", &versions.join(", "));
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let key = user_key(session);
        if let Ok(key) = user.open_subkey_with_flags(&key, KEY_SET_VALUE) {
            let _ = key.delete_value("LastResult");
        }
        let was_declined = user
            .open_subkey(format!(r"{key}\Declined"))
            .is_ok_and(|key| key.get_value::<u32, _>("JAWS").is_ok());
        let is_wanted = match session.get("JAWSSCRIPTS").as_str() {
            "0" => false,
            "1" => true,
            _ => !was_declined,
        };
        session.set("FRESHEN_JAWS_BOX", if is_wanted { "1" } else { "" });
        ERROR_SUCCESS
    })
}

/// Gives the last page what the setup for the user has reported.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenResult(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        if session.get("FRESHEN_REMOVING") == "1" {
            let text =
                "It is uninstalled. Presets and scripts that you have changed are still there.";
            session.set("FRESHEN_RESULT", text);
            return ERROR_SUCCESS;
        }
        let result = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(user_key(session))
            .and_then(|key| key.get_value::<String, _>("LastResult"));
        session.set("FRESHEN_RESULT", &result.unwrap_or_default());
        ERROR_SUCCESS
    })
}

/// Starts the setup for the user. A failure there is logged, and never stops the installation.
fn user_setup(session: &Session, program: &str, arguments: &[&str]) -> u32 {
    if !Path::new(program).is_file() {
        session.log(&format!("{program} is missing"));
        return ERROR_SUCCESS;
    }
    let output = Command::new(program)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(output) => {
            session.log(&String::from_utf8_lossy(&output.stdout));
            session.log(&format!("Setup for the user: {}", output.status));
        }
        Err(e) => session.log(&format!("Setup for the user could not start: {e}")),
    }
    ERROR_SUCCESS
}

/// Runs as the user, after the installation has succeeded.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenApply(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        let arguments: &[&str] = match session.get("JAWSSCRIPTS").as_str() {
            "0" => &["apply", "no-jaws"],
            "1" => &["apply", "jaws"],
            _ => &["apply"],
        };
        user_setup(session, &session.get("FRESHEN_USER_SETUP"), arguments)
    })
}

/// Runs as the user, before the files are removed.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenRemove(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        user_setup(session, &session.data("FRESHEN_USER_SETUP"), &["remove"])
    })
}

/// Runs as the user, if the removal fails later on.
#[unsafe(no_mangle)]
pub extern "system" fn FreshenUndoRemove(handle: MSIHANDLE) -> u32 {
    run(handle, |session| {
        user_setup(session, &session.data("FRESHEN_USER_SETUP"), &["apply"])
    })
}

fn paths(list: &str) -> Vec<&Path> {
    let mut all: Vec<&Path> = Vec::new();
    for path in list.split('|').map(Path::new) {
        if path.is_absolute() && !all.contains(&path) && path.is_file() {
            all.push(path);
        }
    }
    all
}
