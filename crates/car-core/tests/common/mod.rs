//! Loads the raw adapter replies in `testdata/replies.txt`.
#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;

pub fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

/// The reply to `command` as the adapter sent it: lines joined by `\r`, ending `\r\r` before the `>` prompt.
/// `settings` picks the block (the `>>> ` line), since the same command appears under different settings.
pub fn reply(settings: &str, command: &str) -> String {
    let text = std::fs::read_to_string(fixture_path("replies.txt")).unwrap();
    let mut in_block = false;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(s) = line.strip_prefix(">>> ") {
            in_block = s == settings;
        } else if in_block && line.strip_prefix("<<< ") == Some(command) {
            let mut out = String::new();
            for reply_line in lines.by_ref() {
                if reply_line == ">" {
                    return out + "\r";
                }
                out.push_str(reply_line);
                out.push('\r');
            }
        }
    }
    panic!("no fixture for {command} under {settings}");
}
