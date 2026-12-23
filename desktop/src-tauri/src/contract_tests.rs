//! The command names are written down in several places. They must all say the same, or the
//! page could reach something it should not, or miss something it needs.

use crate::command_names::COMMANDS;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const CONFIG: &str = include_str!("../tauri.conf.json");
const SHELL: &str = include_str!("shell.rs");
const CAPABILITY: &str = include_str!("../capabilities/main.json");
const ISOLATION: &str = include_str!("../../isolation/isolation.js");
const TYPES: &str = include_str!("../../../web/src/lib/api/types.ts");
const BINDINGS: &str = include_str!("../../../web/src/lib/api/bindings.ts");

fn names() -> BTreeSet<String> {
    COMMANDS.iter().map(|name| (*name).to_owned()).collect()
}

/// The text between `start` and the next `end`.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = text.split_once(start).unwrap();
    rest.split_once(end).unwrap().0
}

/// The keys of the object type that follows `start`, one level deep.
fn keys(text: &str, start: &str) -> BTreeSet<String> {
    let block = between(text, start, "\n};");
    block
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|line| line.starts_with(|first: char| first.is_ascii_lowercase()))
        .filter_map(|line| line.split_once(':').map(|(name, _)| name.to_owned()))
        .collect()
}

#[test]
fn the_front_end_types_name_the_same_commands() {
    let hidden = between(TYPES, "type NotForThePage =", ";");
    let hidden: BTreeSet<&str> = hidden.split('"').skip(1).step_by(2).collect();

    let mut web = keys(TYPES, "type AppCalls = {");
    web.extend(
        keys(BINDINGS, "export type Calls = {")
            .into_iter()
            .filter(|name| !hidden.contains(name.as_str())),
    );
    // Not in `Commands`: the page asks it once, when it starts to watch.
    web.insert("agent_state".to_owned());

    assert_eq!(web, names());
}

#[test]
fn the_handler_answers_exactly_these_commands() {
    let handled: BTreeSet<String> = between(SHELL, "generate_handler![", "]")
        .split(',')
        .filter_map(|path| path.trim().strip_prefix("commands::"))
        .map(str::to_owned)
        .collect();

    assert_eq!(handled, names());
}

#[test]
fn the_isolation_hook_passes_exactly_these_commands() {
    let passed: BTreeSet<String> = between(ISOLATION, "new Set([", "])")
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();

    assert_eq!(passed, names());
}

#[test]
fn the_capability_allows_exactly_these_commands_and_listening() {
    let capability: serde_json::Value = serde_json::from_str(CAPABILITY).unwrap();
    let allowed: BTreeSet<String> = capability["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|permission| permission.as_str().unwrap().to_owned())
        .collect();

    let mut expected: BTreeSet<String> =
        COMMANDS.iter().map(|name| format!("allow-{}", name.replace('_', "-"))).collect();
    expected.insert("core:event:allow-listen".to_owned());
    expected.insert("core:event:allow-unlisten".to_owned());

    assert_eq!(allowed, expected);
    assert!(capability.get("remote").is_none());
}

/// Tauri hides the isolation frame with an inline style. A new Tauri that writes it differently
/// would show the frame.
#[test]
fn the_content_policy_allows_the_isolation_frames_style() {
    let style = tauri::utils::pattern::isolation::IFRAME_STYLE;
    let hash = STANDARD.encode(Sha256::digest(style.as_bytes()));

    assert!(CONFIG.contains(&format!("style-src 'self' 'sha256-{hash}';")));
}
