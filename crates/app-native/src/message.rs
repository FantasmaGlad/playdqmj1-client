use std::io::{self, IsTerminal, Write};

use rfd::{MessageDialog, MessageLevel};

const TITLE: &str = "PlayDQMJ1";

pub fn print(text: &str) -> Result<(), String> {
    if !has_stream(&io::stdout()) {
        show(MessageLevel::Info, text);
        return Ok(());
    }
    writeln!(io::stdout(), "{text}").map_err(|err| format!("output failed: {err}"))
}

pub fn fail(text: &str, windowed: bool) {
    let stream = has_stream(&io::stderr());
    if stream {
        report(text);
    }
    if !stream || (windowed && !io::stderr().is_terminal()) {
        show(MessageLevel::Error, text);
    }
}

pub fn report(text: &str) {
    drop(writeln!(io::stderr(), "error: {text}"));
}

fn show(level: MessageLevel, text: &str) {
    MessageDialog::new()
        .set_level(level)
        .set_title(TITLE)
        .set_description(text)
        .show();
}

#[cfg(windows)]
fn has_stream(stream: &impl std::os::windows::io::AsRawHandle) -> bool {
    !stream.as_raw_handle().is_null()
}

#[cfg(not(windows))]
const fn has_stream<T>(_: &T) -> bool {
    true
}
