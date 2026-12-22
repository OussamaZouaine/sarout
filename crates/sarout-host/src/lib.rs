//! What the host and the desktop app share. Protocol: docs/PROTOCOL.md.

#![deny(unsafe_code)]

use std::io::{self, Read, Write};

use zeroize::Zeroizing;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod win;

/// The app's executable name, which the host requires at the other end of the pipe.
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

/// One request, one response, in turn: a synchronous pipe handle can't read and write at once.
pub fn forward(
    input: &mut impl Read,
    output: &mut impl Write,
    app: &mut (impl Read + Write),
) -> io::Result<()> {
    while let Some(request) = read_frame(input, MAX_REQUEST)? {
        let response = write_frame(app, &request).and_then(|()| read_frame(app, MAX_RESPONSE));
        let Ok(Some(response)) = response else {
            return write_frame(output, APP_UNAVAILABLE);
        };
        write_frame(output, &response)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn frame(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame(&mut out, body).unwrap();
        out
    }

    // Reads the scripted responses and keeps what was written.
    struct App {
        responses: Cursor<Vec<u8>>,
        requests: Vec<u8>,
    }

    impl Read for App {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.responses.read(buf)
        }
    }

    impl Write for App {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.requests.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn forwards_frames_unchanged_and_reports_a_lost_app() {
        let input = [frame(b"one"), frame(b"two"), frame(b"three")].concat();
        let mut app = App {
            responses: Cursor::new(frame(b"first")),
            requests: Vec::new(),
        };
        let mut output = Vec::new();

        forward(&mut Cursor::new(input), &mut output, &mut app).unwrap();

        assert_eq!(app.requests, [frame(b"one"), frame(b"two")].concat());
        assert_eq!(output, [frame(b"first"), frame(APP_UNAVAILABLE)].concat());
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
