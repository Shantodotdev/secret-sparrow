//! `ssp import` against a fake agent.

mod support;

use ssp_proto::{
    Request, Response,
    error::{ErrorCode, ProtoError},
    types::{EnvImportResult, ImportReply, ProjectRef, WaitReason, Waiting},
};
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicI64, Ordering};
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

/// An agent whose keys get a new `rotated_at` with every import, as when a value changes. It
/// lists the stage that was asked for, and a run is given `granted_keys`.
fn rotating_agent(granted_keys: &'static [(&str, &str)]) -> Sandbox {
    let imports = AtomicI64::new(0);
    Sandbox::with_agent(move |request| match request {
        Request::OfferImport(_) => {
            imports.fetch_add(1, Ordering::SeqCst);
            Ok(Response::OfferImport(ImportReply::Stored(EnvImportResult {
                project: "lantern-shop".to_owned(),
                added: 0,
                changed: 2,
                unchanged: 0,
            })))
        }
        Request::RunEnv(_) => granted(granted_keys),
        Request::ListKeys(asked) => {
            let stage = asked.stage.clone().unwrap_or_else(|| "dev".to_owned());
            let keys = [("DATABASE_URL", DATABASE), ("TOKEN", TOKEN)].map(|(name, value)| {
                let mut key = key(&stage, name, value.len() as u32, None);
                key.rotated_at += imports.load(Ordering::SeqCst);
                key
            });
            listing(keys.into())
        }
        _ => Err(ProtoError::new(ErrorCode::Denied, "denied")),
    })
}

fn import_into(sandbox: &Sandbox, file: &str, stage: &str) {
    sandbox.ssp(&["import", file, "--stage", stage, "--project", "lantern-shop"]).ok();
}

#[test]
fn clean_keeps_a_file_whose_keys_were_imported_again_from_another() {
    let sandbox = rotating_agent(&[("DATABASE_URL", DATABASE), ("TOKEN", TOKEN)]);
    sandbox.write("repo/.env", &env_text());
    // Same names and lengths, other values.
    sandbox.write("repo/tree/.env", &env_text().replace("invented", "modified"));
    import_into(&sandbox, ".env", "dev");
    import_into(&sandbox, "tree/.env", "dev");
    let run = sandbox.ssp(&["run", "--", "/bin/true"]);
    // Only the file imported last can go.
    assert!(run.ok().err.contains("ssp: 1 imported env files are safe"), "{}", run.err);

    let ran = sandbox.ssp(&["import", "--clean", "--yes"]);

    assert!(ran.ok().err.contains("no longer holds"), "{}", ran.err);
    assert!(sandbox.path("repo/.env").exists());
    assert!(!sandbox.path("repo/tree/.env").exists());
}

#[test]
fn a_run_of_another_stage_or_without_every_key_proves_nothing() {
    let sandbox = rotating_agent(&[("DATABASE_URL", DATABASE)]);
    sandbox.write("repo/.env.production", &env_text());
    sandbox.write("repo/.env", &env_text());
    import_into(&sandbox, ".env.production", "prod");
    import_into(&sandbox, ".env", "dev");
    let run = sandbox.ssp(&["run", "--allow-missing", "--", "/bin/true"]);
    assert!(!run.ok().err.contains("safe to delete"), "{}", run.err);

    let ran = sandbox.ssp(&["import", "--clean", "--yes"]);

    assert_eq!(ran.ok().err.matches("has succeeded yet").count(), 2, "{}", ran.err);
    assert!(sandbox.path("repo/.env").exists() && sandbox.path("repo/.env.production").exists());
}

#[test]
fn a_run_says_once_that_an_imported_file_can_go() {
    let sandbox = agent();
    sandbox.write("repo/.env", &env_text());
    import_into(&sandbox, ".env", "dev");
    let line = "ssp: 1 imported env files are safe to delete now, run ssp import --clean";

    let first = sandbox.ssp(&["run", "--", "/bin/true"]);
    assert_eq!(first.ok().err.matches(line).count(), 1, "{}", first.err);
    let second = sandbox.ssp(&["run", "--", "/bin/true"]);
    assert!(!second.ok().err.contains("safe to delete"), "{}", second.err);
}

#[test]
fn clean_keeps_a_file_of_an_old_record() {
    let sandbox = agent();
    sandbox.write("repo/.env", &env_text());
    import_into(&sandbox, ".env", "dev");
    sandbox.ssp(&["run", "--", "/bin/true"]).ok();
    let record = sandbox.read("state/secret-sparrow/imports.json");
    let mut record: serde_json::Value = serde_json::from_str(&record).unwrap();
    record["files"][0].as_object_mut().unwrap().remove("keys");
    sandbox.write("state/secret-sparrow/imports.json", &record.to_string());

    let ran = sandbox.ssp(&["import", "--clean", "--yes"]);

    assert!(ran.ok().err.contains("import it again"), "{}", ran.err);
    assert!(sandbox.path("repo/.env").exists());
}

#[test]
fn a_project_that_is_gone_keeps_only_its_own_file() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::OfferImport(offer) => {
            Ok(Response::OfferImport(ImportReply::Stored(EnvImportResult {
                project: match &offer.project {
                    ProjectRef::Id(id) => id.clone(),
                    ProjectRef::Origin(_) => "lantern-shop".to_owned(),
                },
                added: 2,
                changed: 0,
                unchanged: 0,
            })))
        }
        Request::RunEnv(_) => granted(&[("DATABASE_URL", DATABASE), ("TOKEN", TOKEN)]),
        Request::ListKeys(asked) => match &asked.project {
            Some(ProjectRef::Id(id)) if id == "gone" => {
                Err(ProtoError::new(ErrorCode::NotFound, "there is no such project"))
            }
            _ => listing(vec![
                key("dev", "DATABASE_URL", DATABASE.len() as u32, None),
                key("dev", "TOKEN", TOKEN.len() as u32, None),
            ]),
        },
        _ => Err(ProtoError::new(ErrorCode::Denied, "denied")),
    });
    sandbox.write("repo/kept/.env", &env_text());
    sandbox.write("repo/.env", &env_text());
    sandbox.ssp(&["import", ".env", "--stage", "dev", "--project", "lantern-shop"]).ok();
    sandbox.ssp(&["run", "--", "/bin/true"]).ok();
    // The record of the other project, as after it was proven and then deleted in the app.
    let record = sandbox.read("state/secret-sparrow/imports.json");
    let mut record: serde_json::Value = serde_json::from_str(&record).unwrap();
    let mut gone = record["files"][0].clone();
    gone["project"] = "gone".into();
    gone["path"] = sandbox.path("repo/kept/.env").to_str().unwrap().into();
    let stamp = std::fs::metadata(sandbox.path("repo/kept/.env")).unwrap();
    gone["stamp"] = serde_json::json!({
        "length": stamp.len(), "seconds": stamp.mtime(), "nanos": stamp.mtime_nsec(),
    });
    record["files"].as_array_mut().unwrap().insert(0, gone);
    sandbox.write("state/secret-sparrow/imports.json", &record.to_string());

    let ran = sandbox.ssp(&["import", "--clean", "--yes"]);

    assert!(ran.ok().err.contains("no longer has its project"), "{}", ran.err);
    assert!(sandbox.path("repo/kept/.env").exists());
    assert!(!sandbox.path("repo/.env").exists());
}

#[test]
fn a_key_block_in_the_file_never_puts_its_body_among_the_names() {
    let sandbox = agent();
    let block = "KEY=-----BEGIN INVENTED KEY-----\nQ29udGVudEludmVudGVkRm9yVGVzdA=\n";
    sandbox.write("repo/.env", &format!("{}{block}", env_text()));

    let ran = sandbox.ssp(&["import", ".env", "--stage", "dev", "--project", "lantern-shop"]);

    assert!(ran.ok().err.contains("lines that could not be read: 4, 5"), "{}", ran.err);
    let file = sandbox.read("repo/.ssp.toml");
    assert!(file.contains("keys = [\"DATABASE_URL\", \"TOKEN\"]"), "{file}");
}
