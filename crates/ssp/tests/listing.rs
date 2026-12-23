//! The commands that read the masked listing, and `lock` and `status`.

mod support;

use ssp_proto::{
    Request, Response,
    error::{ErrorCode, ProtoError},
    types::{Done, Status, VaultState},
};
use support::*;

fn vault() -> Sandbox {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::ListKeys(_) => listing(vec![
            key("dev", "DATABASE_URL", 40, Some("aaaa1111")),
            key("prod", "DATABASE_URL", 40, Some("bbbb2222")),
            key("dev", "PORT", 4, None),
            key("prod", "PORT", 4, None),
            key("dev", "SHARED", 20, Some("cccc3333")),
            key("prod", "SHARED", 20, Some("cccc3333")),
            key("dev", "BAD\x1b[2J\u{202e}", 20, Some("dddd4444")),
        ]),
        Request::Status(_) => Ok(Response::Status(Status {
            version: "1\x1b]0;x".to_owned(),
            revision: 1,
            vault: VaultState::Open,
            personal_open: false,
            pin_ready: false,
            security_key_ready: false,
            quick_unlock_until: None,
            env_locks_at: None,
            personal_locks_at: None,
            retry_at: None,
            waiting: 0,
            unlock_wanted: false,
        })),
        Request::Lock(_) => Ok(Response::Lock(Done {})),
        _ => Err(ProtoError::new(ErrorCode::Internal, "not expected")),
    });
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);
    sandbox
}

#[test]
fn every_listing_escapes_what_the_vault_holds() {
    let sandbox = vault();
    for args in [
        &["ls"][..],
        &["ls", "--all", "--json"],
        &["projects"],
        &["diff", "dev", "prod"],
        &["diff", "dev", "prod", "--json"],
        &["check"],
        &["check", "--json"],
        &["status"],
    ] {
        let ran = sandbox.ssp(args);
        ran.ok();
        for text in [&ran.out, &ran.err] {
            assert!(!text.contains(['\x1b', '\u{202e}']), "{args:?}: {text:?}");
        }
    }
}

#[test]
fn ls_and_diff_compare_by_fingerprint() {
    let sandbox = vault();

    let ls = sandbox.ssp(&["ls", "--stage", "dev"]);
    let row = ls.ok().out.lines().find(|line| line.starts_with("PORT")).unwrap();
    assert_eq!(
        row.split_whitespace().collect::<Vec<_>>(),
        ["PORT", "dev", "-", "4", "-", "2026-12-23"]
    );
    assert!(!ls.out.contains("prod"));

    let diff = sandbox.ssp(&["diff", "dev", "prod"]);
    let line = |name: &str| diff.out.lines().find(|line| line.starts_with(name)).unwrap();
    assert!(line("DATABASE_URL").ends_with("different"));
    assert!(line("SHARED").ends_with("same"));
    assert!(line("PORT").ends_with("unknown (short value)"));
    assert!(line("BAD").ends_with("only in dev"));
}

#[test]
fn check_fails_only_when_something_needed_is_missing() {
    let sandbox = vault();
    sandbox.ssp(&["check"]).ok();

    sandbox.write(
        "repo/.ssp.toml",
        "project = \"lantern-shop\"\n[stages.dev]\nkeys = [\"API_KEY\"]\n",
    );
    let ran = sandbox.ssp(&["check"]);

    assert_eq!(ran.code, Some(1));
    assert!(ran.out.contains("missing in the vault: API_KEY"), "{}", ran.out);
    assert!(ran.out.contains("never masked: PORT"), "{}", ran.out);
}

#[test]
fn a_locked_vault_exits_with_3() {
    let sandbox = Sandbox::with_agent(|_| Err(ProtoError::new(ErrorCode::Locked, "locked")));
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);

    for args in [&["ls"][..], &["projects"], &["diff", "dev", "prod"], &["check"]] {
        assert_eq!(sandbox.ssp(args).code, Some(3), "{args:?}");
    }
}

#[test]
fn a_project_file_with_a_value_is_refused_without_quoting_it() {
    let sandbox = vault();
    let value = "invented-leaked-value-77";
    sandbox
        .write("repo/.ssp.toml", &format!("project = \"lantern-shop\"\nAPI_KEY = \"{value}\"\n"));

    for args in [&["ls"][..], &["check"], &["run", "--", "/bin/true"]] {
        let ran = sandbox.ssp(args);
        assert_eq!(ran.code, Some(1));
        ran.hides(&[value]);
    }
}

#[test]
fn there_is_no_command_that_prints_a_value() {
    let sandbox = Sandbox::new();
    for command in ["get", "reveal", "export", "show"] {
        let ran = sandbox.ssp(&[command, "DATABASE_URL", "--stage", "dev"]);
        assert_eq!(ran.code, Some(2));
        assert!(ran.err.contains("ssp run") && ran.err.contains("ssp ls"), "{}", ran.err);
    }
}

#[test]
fn init_lists_the_vaults_key_names_and_keeps_an_existing_file() {
    let sandbox = vault();
    std::fs::remove_file(sandbox.path("repo/.ssp.toml")).unwrap();
    std::fs::create_dir(sandbox.path("repo/src")).unwrap();

    sandbox.ssp_in("repo/src", &["init", "--project", "lantern-shop"]).ok();

    let written = sandbox.read("repo/.ssp.toml");
    assert!(
        written.contains("[stages.dev]\nkeys = [\"DATABASE_URL\", \"PORT\", \"SHARED\"]"),
        "{written}"
    );
    let again = sandbox.ssp(&["init"]);
    assert_eq!(again.code, Some(1));
    assert_eq!(sandbox.read("repo/.ssp.toml"), written);
}
