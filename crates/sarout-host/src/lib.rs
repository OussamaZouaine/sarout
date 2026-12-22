//! What the host and the desktop app share. Protocol: docs/PROTOCOL.md.

#![deny(unsafe_code)]

use std::io::{self, Read, Write};

use zeroize::Zeroizing;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod win;

pub const APP_EXE: &str = "sarout-desktop.exe";
pub const HOST_EXE: &str = "sarout-host.exe";

pub const MAX_REQUEST: usize = 64 * 1024;
pub const MAX_RESPONSE: usize = 1_000_000;

pub const APP_UNAVAILABLE: &[u8] = br#"{"error":"app_unavailable"}"#;

/// `None` when the other side closed between frames.
pub fn read_frame(input: &mut impl Read, max: usize) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    let mut prefix = [0; 4];
    if input.read(&mut prefix[..1])? == 0 {
        return Ok(None);
    }
    input.read_exact(&mut prefix[1..])?;
    let len = u32::from_le_bytes(prefix) as usize;
    if len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too long"));
    }
    let mut body = Zeroizing::new(vec![0; len]);
    input.read_exact(&mut body)?;
    Ok(Some(body))
}

pub fn write_frame(output: &mut impl Write, body: &[u8]) -> io::Result<()> {
    let len = u32::try_from(body.len()).map_err(|_| io::ErrorKind::InvalidData)?;
    output.write_all(&len.to_le_bytes())?;
    output.write_all(body)?;
    output.flush()
}

/// One connection per request: closing it makes the app free, and so wipe, the pipe buffer that
/// held a password, and an app started or restarted since the last request is simply found.
pub fn forward<App: Read + Write>(
    input: &mut impl Read,
    output: &mut impl Write,
    mut connect: impl FnMut() -> io::Result<App>,
) -> io::Result<()> {
    while let Some(request) = read_frame(input, MAX_REQUEST)? {
        let response = connect().and_then(|mut app| {
            write_frame(&mut app, &request)?;
            read_frame(&mut app, MAX_RESPONSE)
        });
        match response {
            Ok(Some(response)) => write_frame(output, &response)?,
            _ => write_frame(output, APP_UNAVAILABLE)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::Cursor;

    use super::*;

    fn frame(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame(&mut out, body).unwrap();
        out
    }

    // Answers one request with a scripted response.
    struct App<'a> {
        response: Cursor<Vec<u8>>,
        requests: &'a RefCell<Vec<u8>>,
    }

    impl Read for App<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.response.read(buf)
        }
    }

    impl Write for App<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.requests.borrow_mut().write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn forwards_each_request_on_its_own_connection() {
        let input = [frame(b"one"), frame(b"two"), frame(b"three")].concat();
        let requests = RefCell::new(Vec::new());
        let mut output = Vec::new();
        let mut calls = 0;

        forward(&mut Cursor::new(input), &mut output, || {
            calls += 1;
            // The app is not running for the second request.
            if calls == 2 {
                return Err(io::ErrorKind::NotFound.into());
            }
            Ok(App {
                response: Cursor::new(frame(format!("answer {calls}").as_bytes())),
                requests: &requests,
            })
        })
        .unwrap();

        assert_eq!(
            requests.into_inner(),
            [frame(b"one"), frame(b"three")].concat()
        );
        let expected = [
            frame(b"answer 1"),
            frame(APP_UNAVAILABLE),
            frame(b"answer 3"),
        ];
        assert_eq!(output, expected.concat());
    }

    #[test]
    fn refuses_long_and_truncated_frames() {
        let long = (MAX_REQUEST as u32 + 1).to_le_bytes();
        assert!(read_frame(&mut &long[..], MAX_REQUEST).is_err());
        assert!(read_frame(&mut &frame(b"cut")[..5], MAX_REQUEST).is_err());
        assert!(read_frame(&mut &[1, 0][..], MAX_REQUEST).is_err());
        assert!(read_frame(&mut &[][..], MAX_REQUEST).unwrap().is_none());
    }
}
