// SPDX-License-Identifier: MIT
//! Makes sure that files only go to the signed-in user, and that nothing here runs with the rights
//! of an administrator.

use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_ALL, GetLastError, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation,
};
use windows_sys::Win32::Security::{
    ACL, ACL_REVISION, AddAccessAllowedAce, CreateRestrictedToken, CreateWellKnownSid,
    DACL_SECURITY_INFORMATION, EqualSid, GetLengthSid, GetTokenInformation, InitializeAcl,
    InitializeSecurityDescriptor, LUA_TOKEN, LookupAccountSidW, SECURITY_DESCRIPTOR,
    SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES, SetKernelObjectSecurity, SetSecurityDescriptorDacl,
    SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DEFAULT_DACL,
    TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_MANDATORY_LABEL, TOKEN_OWNER, TOKEN_QUERY, TOKEN_USER,
    TokenDefaultDacl, TokenElevation, TokenIntegrityLevel, TokenOwner, TokenUser,
    WinLocalServiceSid, WinLocalSystemSid, WinMediumLabelSid, WinNetworkServiceSid,
};
use windows_sys::Win32::Storage::FileSystem::WRITE_DAC;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTS_CURRENT_SERVER_HANDLE, WTSDomainName, WTSFreeMemory,
    WTSQuerySessionInformationW, WTSUserName,
};
use windows_sys::Win32::System::SystemServices::{
    SE_GROUP_INTEGRITY, SECURITY_DESCRIPTOR_REVISION,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, GetCurrentProcess, GetCurrentProcessId, GetExitCodeProcess, INFINITE,
    OpenProcessToken, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Documents, FOLDERID_RoamingAppData, SHGetKnownFolderPath,
};
use windows_sys::core::{GUID, PWSTR};

/// The pseudo handle for the token of this process, as `GetCurrentProcessToken` in C.
const CURRENT: HANDLE = -4isize as HANDLE;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: only made from handles that we own.
        unsafe { CloseHandle(self.0) };
    }
}

fn last_error(what: &str) -> String {
    // SAFETY: has no conditions.
    format!("{what}: Windows error {}", unsafe { GetLastError() })
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// # Safety
/// `text` must be null or end with 0.
unsafe fn from_wide(text: PWSTR) -> OsString {
    if text.is_null() {
        return OsString::new();
    }
    // SAFETY: nothing after the 0 is read.
    unsafe {
        let len = (0..).take_while(|i| *text.add(*i) != 0).count();
        OsString::from_wide(std::slice::from_raw_parts(text, len))
    }
}

/// The token of this process, to make another one from. To read it, the pseudo handle is enough.
fn token() -> Result<Handle, String> {
    let mut token = null_mut();
    let access =
        TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | WRITE_DAC;
    // SAFETY: the pointer is valid.
    if unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut token) } == 0 {
        return Err(last_error("The user could not be determined"));
    }
    Ok(Handle(token))
}

/// The user of the token, as a buffer that begins with a `TOKEN_USER`.
fn user(token: HANDLE) -> Result<Vec<u64>, String> {
    // u64, so that the structure in it is aligned
    let mut buffer = vec![0u64; 64];
    let mut size = 0;
    // SAFETY: the buffer is as long as stated.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer[..]) as u32,
            &mut size,
        )
    };
    if ok == 0 {
        return Err(last_error("The user could not be determined"));
    }
    Ok(buffer)
}

fn is_elevated(token: HANDLE) -> bool {
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0;
    // SAFETY: the buffer is as long as stated.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
    };
    // if in doubt, drop the rights
    ok == 0 || elevation.TokenIsElevated != 0
}

fn session_text(what: i32, session: u32) -> OsString {
    let (mut text, mut size) = (null_mut(), 0);
    // SAFETY: the pointers are valid, and the text is freed as documented.
    unsafe {
        let ok = WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            session,
            what,
            &mut text,
            &mut size,
        );
        if ok == 0 {
            return OsString::new();
        }
        let copy = from_wide(text);
        WTSFreeMemory(text.cast());
        copy
    }
}

/// Why nothing may be set up for the user this runs as, if so: it is not the one who is signed in
/// at this session.
pub fn objection() -> Result<Option<String>, String> {
    let buffer = user(CURRENT)?;
    // SAFETY: filled in by Windows for this type, and aligned.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    for service in [WinLocalSystemSid, WinLocalServiceSid, WinNetworkServiceSid] {
        let mut other = [0u32; SECURITY_MAX_SID_SIZE as usize / 4 + 1];
        let mut size = size_of_val(&other) as u32;
        // SAFETY: the buffer is as long as stated, and both identifiers are valid when compared.
        let is_service = unsafe {
            CreateWellKnownSid(service, null_mut(), other.as_mut_ptr().cast(), &mut size) != 0
                && EqualSid(sid, other.as_mut_ptr().cast()) != 0
        };
        if is_service {
            return Ok(Some("it runs as a system account".into()));
        }
    }
    let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
    let (mut name_size, mut domain_size) = (256, 256);
    let mut kind = 0;
    // SAFETY: the buffers are as long as stated.
    let ok = unsafe {
        LookupAccountSidW(
            null(),
            sid,
            name.as_mut_ptr(),
            &mut name_size,
            domain.as_mut_ptr(),
            &mut domain_size,
            &mut kind,
        )
    };
    if ok == 0 {
        return Err(last_error("The user could not be determined"));
    }
    let name = OsString::from_wide(&name[..name_size as usize]);
    let domain = OsString::from_wide(&domain[..domain_size as usize]);
    let mut session = 0;
    // SAFETY: the pointer is valid.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    let signed_in = session_text(WTSUserName, session);
    let signed_in_domain = session_text(WTSDomainName, session);
    if signed_in.is_empty() {
        return Ok(Some("no user is signed in at this session".into()));
    }
    if !name.eq_ignore_ascii_case(&signed_in) || !domain.eq_ignore_ascii_case(&signed_in_domain) {
        return Ok(Some(
            "it runs as another user than the one who is signed in".into(),
        ));
    }
    Ok(None)
}

/// A copy of the token without the rights of an administrator.
fn limit(token: &Handle) -> Result<Handle, String> {
    let failed = || last_error("The administrator rights could not be dropped");
    let buffer = user(token.0)?;
    let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / 4 + 1];
    let mut size = size_of_val(&sid) as u32;
    let sid: *mut c_void = sid.as_mut_ptr().cast();
    let mut limited = null_mut();
    // SAFETY: the pointers are valid, and the buffers as long as stated.
    unsafe {
        let flags = LUA_TOKEN;
        let none = null();
        if CreateRestrictedToken(token.0, flags, 0, none, 0, null(), 0, none, &mut limited) == 0 {
            return Err(failed());
        }
        let limited = Handle(limited);
        if CreateWellKnownSid(WinMediumLabelSid, null_mut(), sid, &mut size) == 0 {
            return Err(failed());
        }
        let level = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: sid,
                Attributes: SE_GROUP_INTEGRITY as u32,
            },
        };
        let level_size = size_of::<TOKEN_MANDATORY_LABEL>() as u32 + GetLengthSid(sid);
        // new files belong to the user, not to the administrators
        let owner = TOKEN_OWNER {
            Owner: (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid,
        };
        let owner_size = size_of::<TOKEN_OWNER>() as u32;
        let (level, owner) = ((&raw const level).cast(), (&raw const owner).cast());
        if SetTokenInformation(limited.0, TokenIntegrityLevel, level, level_size) == 0
            || SetTokenInformation(limited.0, TokenOwner, owner, owner_size) == 0
        {
            return Err(failed());
        }
        // An administrator's objects are open to administrators only, and the program that gets this
        // token no longer is one. Without this it could not even open its own token.
        let mut acl = [0u32; 64];
        let acl_size = size_of_val(&acl) as u32;
        let acl: *mut ACL = acl.as_mut_ptr().cast();
        let mut system = [0u32; SECURITY_MAX_SID_SIZE as usize / 4 + 1];
        let mut size = size_of_val(&system) as u32;
        let system: *mut c_void = system.as_mut_ptr().cast();
        let user = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let default = TOKEN_DEFAULT_DACL { DefaultDacl: acl };
        let default_size = size_of::<TOKEN_DEFAULT_DACL>() as u32;
        let default = (&raw const default).cast();
        if CreateWellKnownSid(WinLocalSystemSid, null_mut(), system, &mut size) == 0
            || InitializeAcl(acl, acl_size, ACL_REVISION) == 0
            || AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_ALL, user) == 0
            || AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_ALL, system) == 0
            || SetTokenInformation(limited.0, TokenDefaultDacl, default, default_size) == 0
        {
            return Err(failed());
        }
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let descriptor = (&raw mut descriptor).cast();
        if InitializeSecurityDescriptor(descriptor, SECURITY_DESCRIPTOR_REVISION) == 0
            || SetSecurityDescriptorDacl(descriptor, 1, acl, 0) == 0
            || SetKernelObjectSecurity(limited.0, DACL_SECURITY_INFORMATION, descriptor) == 0
        {
            return Err(failed());
        }
        Ok(limited)
    }
}

/// If this runs as administrator, does the same again without those rights, and returns the exit code
/// of that. The output goes to the same place.
pub fn run_without_elevation() -> Result<Option<u32>, String> {
    // Tells the copy that its rights are dropped: Windows goes on calling the token elevated.
    const DROPPED: &str = "TONAL_FRESHEN_LIMITED";
    if !is_elevated(CURRENT) || std::env::var_os(DROPPED).is_some() {
        return Ok(None);
    }
    let limited = limit(&token()?)?;
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    // our own arguments never contain quotes
    let mut line = OsString::from(format!("\"{}\"", program.display()));
    for argument in std::env::args().skip(1) {
        line.push(format!(" \"{argument}\""));
    }
    let (program, mut line) = (wide(program.as_os_str()), wide(&line));
    let outputs = [
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ];
    let start = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESTDHANDLES,
        hStdOutput: outputs[0],
        hStdError: outputs[1],
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: nothing else runs in this process that could read the environment meanwhile. The texts
    // end with 0, the line is writable, and the structures are initialized.
    unsafe {
        std::env::set_var(DROPPED, "1");
        for output in outputs {
            SetHandleInformation(output, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        }
        let ok = CreateProcessAsUserW(
            limited.0,
            program.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            0,
            null(),
            null(),
            &start,
            &mut process,
        );
        if ok == 0 {
            return Err(last_error("The administrator rights could not be dropped"));
        }
        let (process, _thread) = (Handle(process.hProcess), Handle(process.hThread));
        WaitForSingleObject(process.0, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(process.0, &mut code);
        Ok(Some(code))
    }
}

fn folder(id: &GUID) -> Result<PathBuf, String> {
    let mut path = null_mut();
    // SAFETY: the pointers are valid, and the text is freed as documented, also after an error.
    unsafe {
        let result = SHGetKnownFolderPath(id, 0, null_mut(), &mut path);
        let copy = from_wide(path);
        CoTaskMemFree(path.cast());
        if result != 0 {
            return Err(format!("A folder of the user was not found: {result:#x}"));
        }
        Ok(copy.into())
    }
}

pub fn places() -> Result<crate::work::Places, String> {
    Ok(crate::work::Places {
        roaming: folder(&FOLDERID_RoamingAppData)?,
        documents: folder(&FOLDERID_Documents)?,
    })
}
