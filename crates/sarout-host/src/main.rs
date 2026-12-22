//! Started by the browser: forwards its messages to the desktop app and back. Holds no keys.

#![deny(unsafe_code)]

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::fs::File;
    use std::os::windows::io::AsHandle;

    use sarout_host::{
        APP_EXE, APP_UNAVAILABLE, MAX_REQUEST, forward, read_frame, win, write_frame,
    };

    // The raw handles: std's stdin and stdout keep buffered copies of what passes through,
    // passwords included.
    let mut input = File::from(std::io::stdin().as_handle().try_clone_to_owned()?);
    let mut output = File::from(std::io::stdout().as_handle().try_clone_to_owned()?);
    let app = win::pipe_name().and_then(|name| win::connect(&name, &win::beside_me(APP_EXE)?));
    match app {
        Ok(mut app) => forward(&mut input, &mut output, &mut app),
        // Answer only once asked, or the browser may see the host gone before it has written.
        Err(_) => match read_frame(&mut input, MAX_REQUEST)? {
            Some(_) => write_frame(&mut output, APP_UNAVAILABLE),
            None => Ok(()),
        },
    }
}

#[cfg(not(windows))]
fn main() {}
