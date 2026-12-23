//! `ssp import` against a fake agent.

mod support;

use ssp_proto::{
    Request, Response,
    error::{ErrorCode, ProtoError},
    types::{EnvImportResult, ImportReply, WaitReason, Waiting},
};
use support::*;

const DATABASE: &str = "invented-database-password-2";
const TOKEN: &str = "invented-token-9f8e7d6c";

fn agent() -> Sandbox {
    Sandbox::with_agent(|request| match request {
        Request::OfferImport(_) => Ok(Response::OfferImport(ImportReply::Waiting(Waiting {
            ticket: ssp_core::Id::from_bytes([2; 16]),
            reason: WaitReason::Approval,
        }))),
        Request::ImportWait(_) => Ok(Response::ImportWait(ImportReply::Stored(EnvImportResult {
            project: "lantern-shop".to_owned(),
            added: 2,
            changed: 0,
            unchanged: 0,
        }))),
        Request::RunEnv(_) => granted(&[("DATABASE_URL", DATABASE), ("TOKEN", TOKEN)]),
        _ => listing(vec![
            key("dev", "DATABASE_URL", DATABASE.len() as u32, None),
            key("dev", "TOKEN", TOKEN.len() as u32, None),
        ]),
    })
}

fn env_text() -> String {
    format!("# local\nDATABASE_URL={DATABASE}\nexport TOKEN=\"{TOKEN}\"\n")
}

#[test]
fn an_import_offers_the_values_and_lists_only_names() {
    let sandbox = agent();
    sandbox.write("repo/.env", &env_text());

    let ran = sandbox.ssp(&["import", ".env", "--stage", "dev", "--project", "lantern-shop"]);

    ran.ok().hides(&[DATABASE, TOKEN]);
    assert!(
        ran.err.contains("Waiting for approval in Secret Sparrow: import of 2 keys"),
        "{}",
        ran.err
    );
    let file = sandbox.read("repo/.ssp.toml");
    assert!(file.contains("keys = [\"DATABASE_URL\", \"TOKEN\"]"), "{file}");
    assert!(!file.contains("invented"));
    assert!(!sandbox.read("state/secret-sparrow/imports.json").contains("invented"));

    let seen = sandbox.seen.lock().unwrap();
    let Some(Request::OfferImport(offer)) = seen.requests.first() else { panic!("no offer") };
    assert_eq!(offer.values.len(), 2);
    assert_eq!(offer.values[1].value.expose(), TOKEN);
}

#[test]
fn bad_names_are_listed_and_skipped_without_their_values() {
    let sandbox = agent();
    sandbox.write("repo/.env", &format!("{}LD_PRELOAD={TOKEN}\nab+cd/{TOKEN}==\n", env_text()));

    let ran = sandbox.ssp(&["import", ".env", "--stage", "dev", "--project", "lantern-shop"]);

    ran.ok().hides(&[DATABASE, TOKEN]);
    assert!(ran.err.contains("skipped LD_PRELOAD"), "{}", ran.err);
    // Part of the file was left out, so it is never offered for deletion.
    assert!(!sandbox.path("state/secret-sparrow/imports.json").exists());
}

#[test]
fn a_refused_import_changes_nothing_and_quotes_nothing() {
    let sandbox = Sandbox::with_agent(|_| Err(ProtoError::new(ErrorCode::Denied, "denied")));
    sandbox.write("repo/.env", &env_text());

    let ran = sandbox.ssp(&["import", ".env", "--stage", "dev", "--project", "lantern-shop"]);

    assert_eq!(ran.code, Some(4));
    ran.hides(&[DATABASE, TOKEN]);
    assert!(!sandbox.path("repo/.ssp.toml").exists());
}

#[test]
fn clean_deletes_only_after_a_successful_run_and_with_consent() {
    let sandbox = agent();
    sandbox.write("repo/.env", &env_text());
    sandbox
        .ssp(&["import", ".env", "--stage", "dev", "--project", "lantern-shop", "--delete"])
        .ok();

    let before = sandbox.ssp(&["import", "--clean", "--yes"]);
    assert!(before.ok().err.contains("no `ssp run`"), "{}", before.err);
    assert!(sandbox.path("repo/.env").exists());

    assert_eq!(sandbox.ssp(&["run", "--", "/bin/false"]).code, Some(1));
    sandbox.ssp(&["import", "--clean", "--yes"]).ok();
    assert!(sandbox.path("repo/.env").exists());

    sandbox.ssp(&["run", "--", "/bin/true"]).ok();
    let unasked = sandbox.ssp(&["import", "--clean"]);
    assert_eq!(unasked.code, Some(2));
    assert!(sandbox.path("repo/.env").exists());

    sandbox.ssp(&["import", "--clean", "--yes"]).ok().hides(&[DATABASE, TOKEN]);
    assert!(!sandbox.path("repo/.env").exists());
}

#[test]
fn clean_keeps_a_file_that_changed_after_the_import() {
    let sandbox = agent();
    sandbox.write("repo/.env", &env_text());
    sandbox.ssp(&["import", ".env", "--stage", "dev", "--project", "lantern-shop"]).ok();
    sandbox.ssp(&["run", "--", "/bin/true"]).ok();
    sandbox.write("repo/.env", &format!("{}NEW=invented-new-value\n", env_text()));

    let ran = sandbox.ssp(&["import", "--clean", "--yes"]);

    assert!(ran.ok().err.contains("changed after the import"), "{}", ran.err);
    assert!(sandbox.path("repo/.env").exists());
}

#[test]
fn find_covers_every_worktree_and_shows_conflicts_without_values() {
    let sandbox = Sandbox::new();
    let main = sandbox.path("main");
    std::fs::create_dir(&main).unwrap();
    git(&main, &["init", "-q"]);
    sandbox.write("main/.ssp.toml", "project = \"lantern-shop\"\n");
    git(&main, &["add", ".ssp.toml"]);
    git(&main, &["commit", "-q", "-m", "start"]);
    git(&main, &["worktree", "add", "-q", "../tree"]);
    sandbox.write("main/.env", &env_text());
    sandbox.write("main/.env.example", "DATABASE_URL=\n");
    sandbox.write("main/node_modules/x/.env", "IGNORED=1\n");
    sandbox.write("tree/.env", &format!("DATABASE_URL=invented-other-value\nTOKEN={TOKEN}\n"));
    sandbox.write("tree/api/.env.production", &env_text());

    let ran = sandbox.ssp_in("main", &["import", "--find"]);

    ran.ok().hides(&[DATABASE, TOKEN, "invented-other-value"]);
    assert!(ran.out.contains("Project lantern-shop"), "{}", ran.out);
    assert!(ran.out.contains("DATABASE_URL (dev): different"), "{}", ran.out);
    assert!(ran.out.contains("TOKEN (dev): same"), "{}", ran.out);
    assert!(ran.out.contains("tree/api/.env.production --stage prod"), "{}", ran.out);
    assert!(!ran.out.contains("example") && !ran.out.contains("IGNORED"));
}
