//! Started by the browser: forwards its messages to the desktop app and back. Holds no keys.

#![deny(unsafe_code)]

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::fs::File;
    use std::os::windows::io::AsHandle;

    use sarout_host::{APP_EXE, forward, win};

    // The raw handles: std's stdin and stdout keep buffered copies of what passes through,
    // passwords included.
    let mut input = File::from(std::io::stdin().as_handle().try_clone_to_owned()?);
    let mut output = File::from(std::io::stdout().as_handle().try_clone_to_owned()?);
    let pipe = win::pipe_name()?;
    let server = win::beside_me(APP_EXE)?;
    forward(&mut input, &mut output, || win::connect(&pipe, &server))
}

#[cfg(not(windows))]
fn main() {}
