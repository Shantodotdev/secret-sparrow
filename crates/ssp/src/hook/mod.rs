//! The Claude Code guard hook: refuses commands that would show secret values.
//!
//! It guards against mistakes, not against a program that wants to leak: it reads the command text
//! only, so scripts, aliases, variables, interpreters and many other ways go unnoticed. When it is
//! unsure it allows the command. See `docs/HOOK.md`.
//!
//! The hook never gets in the way when it fails: every failure of its own exits with 0.

mod rules;
pub mod settings;
mod words;

use crate::output::note;
use serde::Deserialize;
use std::{ffi::OsString, io::Read, panic};

/// The argument that the installed hook command ends with.
pub const EVENT: &str = "claude-pretooluse";

const MAX_EVENT_LEN: u64 = 1024 * 1024;
/// The exit code that tells Claude Code to block the tool call.
const BLOCK: u8 = 2;

#[derive(Deserialize)]
struct Event {
    tool_name: String,
    tool_input: ToolInput,
}

#[derive(Deserialize)]
struct ToolInput {
    command: Option<String>,
    file_path: Option<String>,
}

/// Runs `ssp hook <args>` and returns its exit code.
pub fn main(args: &[OsString]) -> u8 {
    if !args.first().is_some_and(|event| event == EVENT) {
        return 0;
    }
    // A panic message would only confuse the agent's transcript.
    panic::set_hook(Box::new(|_| {}));

    let reason = panic::catch_unwind(|| {
        let mut data = Vec::new();
        std::io::stdin().take(MAX_EVENT_LEN + 1).read_to_end(&mut data).ok()?;
        if data.len() as u64 > MAX_EVENT_LEN {
            return None;
        }

        decide(&data)
    });

    match reason {
        Ok(Some(reason)) => {
            note(&format!(
                "Secret Sparrow blocked this: {reason}. It could show secret values. Use `ssp ls` \
                 to see key names and `ssp diff <stage> <stage>` to compare values."
            ));
            BLOCK
        }
        _ => 0,
    }
}

/// Why the tool call in the event is refused, or nothing when it is allowed.
fn decide(event: &[u8]) -> Option<&'static str> {
    let event: Event = serde_json::from_slice(event).ok()?;
    match event.tool_name.as_str() {
        "Bash" => rules::check_command(&event.tool_input.command?),
        "Read" => rules::check_read(&event.tool_input.file_path?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_judged_by_tool_and_input() {
        let decide = |text: &str| decide(text.as_bytes());
        assert!(decide(r#"{"tool_name":"Bash","tool_input":{"command":"printenv"}}"#).is_some());
        let read = r#"{"tool_name":"Read","tool_input":{"file_path":"/proc/1/environ"}}"#;
        assert!(decide(read).is_some());
        let other = r#"{"tool_name":"Write","tool_input":{"command":"printenv"}}"#;
        assert!(decide(other).is_none());
        assert!(decide("not json").is_none());
        assert!(decide(r#"{"tool_name":"Bash","tool_input":{"command":7}}"#).is_none());
    }
}
