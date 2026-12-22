//! The pipe's name, its access list and the check of who is at the other end.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_BUSY, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{HSTRING, PWSTR};

// The server may ask who we are, never act as us.
const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;

pub fn pipe_name() -> io::Result<String> {
    Ok(format!(r"\\.\pipe\sarout-{}", user_sid()?))
}

/// Where `name` is installed: next to the running executable.
pub fn beside_me(name: &str) -> io::Result<PathBuf> {
    let me = std::env::current_exe()?;
    Ok(me.parent().ok_or(io::ErrorKind::NotFound)?.join(name))
}

/// Connects to the app, failing unless the process serving the pipe is `server`.
pub fn connect(pipe: &str, server: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION);
    let mut tries = 0;
    let file = loop {
        match options.open(pipe) {
            // Every instance is taken until the app creates the next one.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            result => break result?,
        }
    };
    let mut pid = 0;
    // SAFETY: the handle is open for the whole call and `pid` is a valid out pointer.
    unsafe { GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut pid) }?;
    require_image(pid, server)?;
    Ok(file)
}

/// Fails unless the client of this server end of a pipe is `client`.
pub fn require_client(pipe: RawHandle, client: &Path) -> io::Result<()> {
    let mut pid = 0;
    // SAFETY: the caller's pipe is open for the whole call and `pid` is a valid out pointer.
    unsafe { GetNamedPipeClientProcessId(HANDLE(pipe), &mut pid) }?;
    require_image(pid, client)
}

fn require_image(pid: u32, expected: &Path) -> io::Result<()> {
    if process_path(pid)?.canonicalize()? != expected.canonicalize()? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unexpected process at the other end of the pipe",
        ));
    }
    Ok(())
}

fn process_path(pid: u32) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 32 * 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: the handle is closed below; `len` is the buffer's size on the way in.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result?;
    }
    Ok(OsString::from_wide(&buffer[..len as usize]).into())
}

fn user_sid() -> io::Result<String> {
    // SAFETY: the buffer is as long as Windows asked for and aligned for TOKEN_USER (u64s), the
    // SID pointer points into it, and the string Windows allocates is freed after copying.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut len = 0;
        // Fails by design: it only reports the length.
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
        let result = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            len,
            &mut len,
        );
        let _ = CloseHandle(token);
        result?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let sid = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        sid.map_err(|_| io::ErrorKind::InvalidData.into())
    }
}

/// An access list naming the current user and nobody else.
pub struct OwnerOnly(SECURITY_ATTRIBUTES);

// SAFETY: it owns its descriptor, which nothing changes after `new`.
unsafe impl Send for OwnerOnly {}

impl OwnerOnly {
    pub fn new() -> io::Result<Self> {
        let sddl = HSTRING::from(format!("D:P(A;;GA;;;{})", user_sid()?));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` outlives the call and `descriptor` is a valid out pointer.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }?;
        Ok(Self(SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        }))
    }

    /// A `SECURITY_ATTRIBUTES` pointer, valid while `self` lives.
    pub fn as_ptr(&mut self) -> *mut std::ffi::c_void {
        (&raw mut self.0).cast()
    }
}

impl Drop for OwnerOnly {
    fn drop(&mut self) {
        // SAFETY: Windows allocated the descriptor with LocalAlloc and only we hold it.
        unsafe { LocalFree(Some(HLOCAL(self.0.lpSecurityDescriptor))) };
    }
}
