use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager};

pub const CLEAR_AFTER: Duration = Duration::from_secs(30);

/// The clipboard sequence number right after our last copy. Clearing compares it with the current
/// one, so a value the user copied since (in any app) is never wiped, and we never hold the secret.
#[derive(Default)]
pub struct Clipboard(Mutex<Option<u32>>);

impl Clipboard {
    fn last(&self) -> MutexGuard<'_, Option<u32>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn copy(&self, app: &AppHandle, text: &str) -> Result<(), String> {
        if text.is_empty() {
            return Err("there is nothing to copy".into());
        }
        let mut last = self.last();
        let seq = win::write(text)?;
        *last = Some(seq);
        drop(last);
        let app = app.clone();
        thread::spawn(move || {
            thread::sleep(CLEAR_AFTER);
            while !app.state::<Clipboard>().clear_if(seq) {
                thread::sleep(RETRY_EVERY);
            }
        });
        Ok(())
    }

    /// One attempt; false only when another app held the clipboard. The sequence number is kept
    /// until a clear gets through, so a busy clipboard can't make us forget the copy.
    pub fn clear(&self) -> bool {
        let seq = *self.last();
        seq.is_none_or(|seq| self.clear_if(seq))
    }

    fn clear_if(&self, seq: u32) -> bool {
        let mut last = self.last();
        if *last != Some(seq) {
            return true;
        }
        if !win::clear_if(seq) {
            return false;
        }
        *last = None;
        true
    }
}

const RETRY_EVERY: Duration = Duration::from_secs(1);

/// On lock: a locked vault shouldn't leave a password behind, even when a clipboard monitor
/// holds the clipboard at that moment, so a busy clipboard is retried in the background.
pub fn clear_soon(app: &AppHandle) {
    if app.state::<Clipboard>().clear() {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        while !app.state::<Clipboard>().clear() {
            thread::sleep(RETRY_EVERY);
        }
    });
}

/// On exit the process ends with no background thread left to retry, so try a few times here.
pub fn clear_before_exit(app: &AppHandle) {
    let clipboard = app.state::<Clipboard>();
    for _ in 0..5 {
        if clipboard.clear() {
            return;
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use std::thread;
    use std::time::Duration;

    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::core::{PCWSTR, w};
    use zeroize::Zeroizing;

    // Defined in Win32_System_Ole, a large feature to enable for one constant.
    const CF_UNICODETEXT: u32 = 13;

    /// The clipboard, held open until dropped, so every early return closes it.
    struct Open;

    impl Open {
        fn new() -> Result<Self, String> {
            // Another app may hold it for a moment, such as a clipboard monitor reading a change.
            for _ in 0..10 {
                // SAFETY: plain call. No owner window: we only place immediately rendered data,
                // which needs none.
                if unsafe { OpenClipboard(None) }.is_ok() {
                    return Ok(Open);
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err("the clipboard is in use by another app".into())
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: this thread opened the clipboard in Open::new.
            let _ = unsafe { CloseClipboard() };
        }
    }

    pub fn write(text: &str) -> Result<u32, String> {
        // Sized up front so collecting never reallocates and leaves an unzeroized copy behind.
        let mut wide = Zeroizing::new(Vec::with_capacity(text.len() + 1));
        wide.extend(text.encode_utf16());
        wide.push(0);
        // SAFETY: a u16 slice viewed as its bytes; same allocation, twice the length.
        let bytes =
            unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };

        let open = Open::new()?;
        // SAFETY: the clipboard is open on this thread.
        unsafe { EmptyClipboard() }.map_err(|e| e.to_string())?;
        // Keeps the value out of Win+V history and cloud clipboard sync, and asks clipboard
        // managers to skip it. Placed before the text, and required: without them the password
        // would outlive the auto-clear in the history.
        let zero = 0u32.to_ne_bytes();
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            if let Err(e) = register(name).and_then(|format| set(format, &zero)) {
                // SAFETY: the clipboard is open on this thread.
                let _ = unsafe { EmptyClipboard() };
                return Err(e);
            }
        }
        set(CF_UNICODETEXT, bytes)?;
        drop(open);
        // SAFETY: plain call. Read only after closing: CloseClipboard adds the text formats Windows
        // derives from CF_UNICODETEXT, which bumps the number again. An app copying in the
        // microseconds between would get its copy cleared after 30 s if nothing else changed.
        Ok(unsafe { GetClipboardSequenceNumber() })
    }

    /// False when the clipboard couldn't be opened, so the caller retries.
    pub fn clear_if(seq: u32) -> bool {
        let Ok(_open) = Open::new() else {
            return false;
        };
        // SAFETY: the clipboard is open on this thread; checking while it is open means no other
        // app can copy between the check and the clear.
        unsafe {
            if GetClipboardSequenceNumber() == seq {
                let _ = EmptyClipboard();
            }
        }
        true
    }

    fn register(name: PCWSTR) -> Result<u32, String> {
        // SAFETY: `name` is a static, NUL-terminated wide string.
        match unsafe { RegisterClipboardFormatW(name) } {
            0 => Err("couldn't register a clipboard format".into()),
            format => Ok(format),
        }
    }

    fn set(format: u32, bytes: &[u8]) -> Result<(), String> {
        // SAFETY: the block is `bytes.len()` long, locked before the copy and unlocked after.
        // SetClipboardData takes ownership on success; on failure the block is still ours to free.
        // GlobalUnlock and GlobalFree report success as an error (their result is zero), so both
        // results are ignored.
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| e.to_string())?;
            let ptr = GlobalLock(mem);
            if ptr.is_null() {
                let _ = GlobalFree(Some(mem));
                return Err("couldn't lock clipboard memory".into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(mem);
            if let Err(e) = SetClipboardData(format, Some(HANDLE(mem.0))) {
                let _ = GlobalFree(Some(mem));
                return Err(e.to_string());
            }
        }
        Ok(())
    }

    // Uses the real clipboard and overwrites what the user copied, so it runs only on request:
    // cargo test -p sarout-desktop -- --ignored
    #[test]
    #[ignore = "overwrites the system clipboard"]
    fn clears_only_its_own_copy() {
        use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
        // SAFETY: plain call.
        let has_text = || unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) }.is_ok();

        let first = write("first").unwrap();
        // SAFETY: plain call.
        assert_eq!(first, unsafe { GetClipboardSequenceNumber() });
        let second = write("second").unwrap();
        assert!(clear_if(first));
        assert!(
            has_text(),
            "a newer copy must survive the older copy's clear"
        );
        assert!(clear_if(second));
        assert!(!has_text());
    }
}

#[cfg(not(windows))]
mod win {
    pub fn write(_text: &str) -> Result<u32, String> {
        Err("copying is supported only on Windows".into())
    }

    pub fn clear_if(_seq: u32) -> bool {
        true
    }
}
