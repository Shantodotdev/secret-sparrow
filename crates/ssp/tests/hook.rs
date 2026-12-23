//! The guard hook and its installation.

#![allow(clippy::unwrap_used, reason = "a helper that cannot set up fails the test")]

mod support;

use std::{
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    process::Stdio,
};
use support::*;

fn hook(sandbox: &Sandbox, args: &[&str], event: &[u8]) -> Ran {
    let mut child = sandbox
        .command("repo", args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(event);
    Ran::from(child.wait_with_output().unwrap())
}

#[test]
fn the_hook_blocks_with_2_and_stays_out_of_the_way_when_it_fails() {
    let sandbox = Sandbox::new();
    let args = ["hook", "claude-pretooluse"];

    let ran = hook(&sandbox, &args, br#"{"tool_name":"Bash","tool_input":{"command":"printenv"}}"#);
    assert_eq!(ran.code, Some(2));
    assert!(ran.err.contains("ssp ls") && ran.err.contains("ssp diff"), "{}", ran.err);

    let huge = format!(
        r#"{{"tool_name":"Bash","tool_input":{{"command":"printenv #{}"}}}}"#,
        "x".repeat(1_100_000)
    );
    for event in [&b"not json"[..], b"", b"\xff\xfe", huge.as_bytes()] {
        assert_eq!(hook(&sandbox, &args, event).code, Some(0));
    }
    for args in [&["hook"][..], &["hook", "another-event"], &["hook", "--new-flag"]] {
        assert_eq!(hook(&sandbox, args, b"{}").code, Some(0));
    }
}

const SETTINGS: &str = r#"{
    "zeta": 1,
    "model": "invented",
    "hooks": {
        "PreToolUse": [
            {
                "matcher": "Write",
                "hooks": [{ "type": "command", "command": "other-tool check" }]
            }
        ]
    },
    "alpha": [1.5, -2, null, true]
}
"#;

fn parsed(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn installing_keeps_the_rest_and_removing_restores_it() {
    let sandbox = Sandbox::new();
    sandbox.write("home/.claude/settings.json", SETTINGS);

    sandbox.ssp(&["install-hook"]).ok();
    let installed = sandbox.read("home/.claude/settings.json");
    let order: Vec<_> = ["\"zeta\"", "\"model\"", "\"hooks\"", "\"alpha\""]
        .map(|name| installed.find(name).unwrap())
        .into();
    assert!(order.is_sorted(), "{installed}");
    assert!(installed.starts_with("{\n    \"zeta\""));
    let entry = &parsed(&installed)["hooks"]["PreToolUse"][1];
    assert_eq!(entry["matcher"], "Bash|Read");
    let command = entry["hooks"][0]["command"].as_str().unwrap();
    assert!(command.starts_with('/') && command.ends_with(" hook claude-pretooluse"));
    assert_eq!(sandbox.read("home/.claude/settings.json.ssp-backup"), SETTINGS);

    sandbox.ssp(&["install-hook"]).ok();
    assert_eq!(sandbox.read("home/.claude/settings.json"), installed);
    let status = sandbox.ssp(&["install-hook", "--status", "--json"]);
    assert_eq!(parsed(&status.ok().out)["installed"], true);

    sandbox.ssp(&["install-hook", "--remove"]).ok();
    assert_eq!(parsed(&sandbox.read("home/.claude/settings.json")), parsed(SETTINGS));
    assert_eq!(sandbox.read("home/.claude/settings.json.ssp-backup"), SETTINGS);
}

#[test]
fn invalid_settings_are_left_alone() {
    let sandbox = Sandbox::new();
    for text in ["{ // comment\n}", "[1]", "{\"hooks\": 5}", "{\"a\": "] {
        sandbox.write("home/.claude/settings.json", text);
        assert_eq!(sandbox.ssp(&["install-hook"]).code, Some(1), "{text}");
        assert_eq!(sandbox.read("home/.claude/settings.json"), text);
    }
}

#[test]
fn a_linked_settings_file_is_written_at_its_target() {
    let sandbox = Sandbox::new();
    sandbox.write("dotfiles/claude.json", "{}\n");
    std::fs::create_dir_all(sandbox.path("config")).unwrap();
    symlink("../dotfiles/claude.json", sandbox.path("config/settings.json")).unwrap();

    let mut command = sandbox.command("repo", &["install-hook"]);
    command.env("CLAUDE_CONFIG_DIR", sandbox.path("config"));
    Ran::from(command.output().unwrap()).ok();

    assert!(std::fs::symlink_metadata(sandbox.path("config/settings.json")).unwrap().is_symlink());
    assert!(sandbox.read("dotfiles/claude.json").contains("claude-pretooluse"));
}

#[test]
fn from_an_appimage_the_hook_runs_a_copy_that_stays() {
    let sandbox = Sandbox::new();
    let mounted = sandbox.path(".mount_invented/usr/bin/ssp");
    std::fs::create_dir_all(mounted.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_ssp"), &mounted).unwrap();
    let mut command = std::process::Command::new(&mounted);
    command.arg("install-hook").env_clear().env("HOME", sandbox.path("home"));
    Ran::from(command.output().unwrap()).ok();
    std::fs::remove_dir_all(sandbox.path(".mount_invented")).unwrap();

    let copy = sandbox.path("home/.local/share/secret-sparrow/bin/ssp");
    assert_eq!(std::fs::metadata(&copy).unwrap().permissions().mode() & 0o777, 0o755);
    assert!(sandbox.read("home/.claude/settings.json").contains(copy.to_str().unwrap()));
    let status = sandbox.ssp(&["install-hook", "--status", "--json"]);
    assert_eq!(parsed(&status.ok().out)["installed"], true);

    // A hook whose program is gone does not guard anything.
    std::fs::remove_file(&copy).unwrap();
    let status = sandbox.ssp(&["install-hook", "--status", "--json"]);
    assert_eq!(parsed(&status.ok().out)["installed"], false);
}
