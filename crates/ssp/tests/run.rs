//! `ssp run` against a fake agent.

mod support;

use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use ssp_proto::{
    Request, Response,
    error::{ErrorCode, ProtoError},
    types::{ProjectRef, WaitReason},
};
use std::{
    os::unix::process::ExitStatusExt,
    process::Stdio,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
use support::*;

const VALUE: &str = "invented-database-password-1";
const ARGS: [&str; 4] = ["run", "--", "/bin/sh", "-c"];

fn run(script: &str) -> Vec<&str> {
    [&ARGS[..], &[script]].concat()
}

#[test]
fn waits_tell_each_reason_once_then_the_program_gets_the_values() {
    let asked = AtomicUsize::new(0);
    let sandbox = Sandbox::with_agent(move |request| match request {
        Request::ListKeys(_) => Err(ProtoError::new(ErrorCode::Locked, "locked")),
        Request::RunEnv(_) => Ok(Response::RunEnv(waiting(WaitReason::Unlock))),
        _ => Ok(Response::RunWait(match asked.fetch_add(1, Ordering::SeqCst) {
            0 => waiting(WaitReason::Unlock),
            1 | 2 => waiting(WaitReason::Approval),
            _ => grant(&[("DATABASE_URL", VALUE), ("PORT", "3000")]),
        })),
    });
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);

    // The exit code says whether the child saw the values, so masking does not matter here.
    let script = format!("[ \"$DATABASE_URL\" = {VALUE} ] && [ $PORT = 3000 ] && exit 7");
    let ran = sandbox.ssp(&run(&script));

    assert_eq!(ran.code, Some(7), "{}", ran.err);
    assert_eq!(ran.err.matches("Waiting for you to unlock Secret Sparrow...").count(), 1);
    let approval = format!("Waiting for approval in Secret Sparrow: sh -c {script}");
    assert_eq!(ran.err.matches("Waiting for approval").count(), 1);
    assert!(ran.err.contains(&approval[..60]), "{}", ran.err);

    let seen = sandbox.seen.lock().unwrap();
    let Some(Request::RunEnv(asked)) = seen.requests.iter().find(|r| r.name() == "RunEnv") else {
        panic!("no run request");
    };
    assert_eq!(asked.project, ProjectRef::Id("lantern-shop".to_owned()));
    assert_eq!(asked.stage, "dev");
    assert_eq!(asked.command[0], "/bin/sh");
    assert_eq!(asked.keys.iter().collect::<Vec<_>>(), ["DATABASE_URL", "PORT"]);
    assert!(!asked.unmasked);
}

#[test]
fn the_program_does_not_inherit_the_socket() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => granted(&[]),
        _ => listing(Vec::new()),
    });
    sandbox.write("repo/.ssp.toml", "project = \"lantern-shop\"\n");

    let ran = sandbox.ssp(&run("ls -l /proc/$$/fd"));

    ran.ok();
    assert!(!ran.out.contains("socket:"), "{}", ran.out);
}

#[test]
fn a_denial_and_a_timeout_exit_with_4_and_run_nothing() {
    for code in [ErrorCode::Denied, ErrorCode::TimedOut] {
        let sandbox = Sandbox::with_agent(move |request| match request {
            Request::RunEnv(_) => Ok(Response::RunEnv(waiting(WaitReason::Approval))),
            Request::RunWait(_) => Err(ProtoError::new(code, "not allowed \x1b[2J")),
            _ => Err(ProtoError::new(ErrorCode::Locked, "locked")),
        });
        sandbox.write("repo/.ssp.toml", PROJECT_FILE);

        let ran = sandbox.ssp(&run("touch ran"));

        assert_eq!(ran.code, Some(4));
        assert!(!ran.err.contains('\x1b'));
        assert!(!sandbox.path("repo/ran").exists());
    }
}

#[test]
fn ctrl_c_while_waiting_ends_ssp_and_drops_the_connection() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => Ok(Response::RunEnv(waiting(WaitReason::Approval))),
        Request::RunWait(_) => Ok(Response::RunWait(waiting(WaitReason::Approval))),
        _ => Err(ProtoError::new(ErrorCode::Locked, "locked")),
    });
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);
    let mut child = sandbox
        .command("repo", &run("true"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !sandbox.names().contains(&"RunWait") {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(20));
    }

    kill(Pid::from_raw(child.id().try_into().unwrap()), Signal::SIGINT).unwrap();

    assert_eq!(child.wait().unwrap().signal(), Some(Signal::SIGINT as i32));
    while sandbox.seen.lock().unwrap().disconnects == 0 {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_missing_key_stops_the_run_before_anyone_is_asked() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => granted(&[("PORT", "3000")]),
        _ => listing(vec![key("dev", "PORT", 4, None)]),
    });
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);

    let ran = sandbox.ssp(&run("true"));
    assert_eq!(ran.code, Some(1));
    assert!(ran.err.contains("DATABASE_URL"), "{}", ran.err);
    assert!(!sandbox.names().contains(&"RunEnv"));

    let ran = sandbox.ssp(&["run", "--allow-missing", "--", "/bin/true"]);
    ran.ok();
    let seen = sandbox.seen.lock().unwrap();
    let Some(Request::RunEnv(asked)) = seen.requests.last() else { panic!("no run request") };
    assert_eq!(asked.keys.iter().collect::<Vec<_>>(), ["PORT"]);
}

#[test]
fn allow_missing_never_widens_the_request_to_every_key() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => granted(&[("OTHER", "invented-other")]),
        _ => listing(vec![key("dev", "OTHER", 20, None)]),
    });
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);

    let ran = sandbox.ssp(&["run", "--allow-missing", "--", "/bin/true"]);

    assert_eq!(ran.code, Some(1));
    assert!(!sandbox.names().contains(&"RunEnv"));
}

#[test]
fn only_the_asked_and_harmless_keys_reach_the_program() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => granted(&[
            ("PORT", "3000"),
            ("EXTRA", "invented-extra"),
            ("LD_PRELOAD", "/tmp/invented.so"),
        ]),
        _ => Err(ProtoError::new(ErrorCode::Locked, "locked")),
    });
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);

    let ran = sandbox.ssp(&[
        "run",
        "--only",
        "PORT",
        "--",
        "/bin/sh",
        "-c",
        "[ $PORT = 3000 ] && [ -z \"$EXTRA$LD_PRELOAD\" ]",
    ]);

    ran.ok().hides(&["invented-extra"]);
}

#[test]
fn worktrees_of_one_repository_name_the_same_project() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => granted(&[]),
        _ => listing(Vec::new()),
    });
    let main = sandbox.path("main");
    std::fs::create_dir(&main).unwrap();
    git(&main, &["init", "-q"]);
    git(&main, &["remote", "add", "origin", "https://bot:invented-token@GitHub.com/acme/shop.git"]);
    git(&main, &["commit", "-q", "--allow-empty", "-m", "start"]);
    git(&main, &["worktree", "add", "-q", "../elsewhere/tree"]);

    for folder in ["main", "elsewhere/tree"] {
        sandbox.ssp_in(folder, &["run", "--", "/bin/true"]).ok().hides(&["invented-token"]);
    }

    let seen = sandbox.seen.lock().unwrap();
    let projects: Vec<_> = seen
        .requests
        .iter()
        .filter_map(|request| match request {
            Request::RunEnv(run) => Some(run.project.clone()),
            _ => None,
        })
        .collect();
    let origin = ProjectRef::Origin("github.com/acme/shop".to_owned());
    assert_eq!(projects, [origin.clone(), origin]);
}

#[test]
fn a_missing_agent_is_started_once_and_then_explained() {
    let sandbox = Sandbox::new();
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);

    let ran = sandbox.ssp(&run("true"));

    assert_eq!(ran.code, Some(1));
    assert!(ran.err.contains("systemctl --user start sspd"), "{}", ran.err);
    assert_eq!(sandbox.read("systemctl.log"), "--user --no-ask-password start sspd\n");
    sandbox.ssp(&["lock"]).ok();
    assert_eq!(sandbox.read("systemctl.log").lines().count(), 1);
}

#[test]
fn a_locked_vault_leaves_missing_keys_to_the_agent_and_names_them_after() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::ListKeys(_) => Err(ProtoError::new(ErrorCode::Locked, "locked")),
        Request::RunEnv(asked) if asked.allow_missing => granted(&[("PORT", "3000")]),
        _ => Err(ProtoError::new(ErrorCode::Invalid, "a key is missing")),
    });
    sandbox.write("repo/.ssp.toml", PROJECT_FILE);

    let ran = sandbox.ssp(&["run", "--allow-missing", "--", "/bin/true"]);
    assert!(ran.ok().err.contains("running without: DATABASE_URL"), "{}", ran.err);

    assert_eq!(sandbox.ssp(&["run", "--", "/bin/true"]).code, Some(1));
    // A shell never insists on every key.
    let ran = sandbox.ssp(&["shell"]);
    assert!(ran.ok().err.contains("running without: DATABASE_URL"), "{}", ran.err);
}

#[test]
fn an_agent_that_goes_away_while_we_wait_is_named() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => Ok(Response::RunEnv(waiting(WaitReason::Approval))),
        // The connection drops instead of an answer.
        Request::RunWait(_) => panic!("the invented agent stops"),
        _ => listing(Vec::new()),
    });
    sandbox.write("repo/.ssp.toml", "project = \"lantern-shop\"\n");

    let ran = sandbox.ssp(&["run", "--", "/bin/true"]);

    assert_eq!(ran.code, Some(1));
    assert!(
        ran.err.contains("The agent stopped or restarted. Run the command again."),
        "{}",
        ran.err
    );
}

#[test]
fn a_replaced_env_file_is_named_and_left_alone() {
    let sandbox = Sandbox::with_agent(|request| match request {
        Request::RunEnv(_) => granted(&[("TOKEN", "invented-token-9f8e7d6c")]),
        _ => listing(Vec::new()),
    });
    sandbox.write("repo/.ssp.toml", "project = \"lantern-shop\"\n");

    let ran =
        sandbox.ssp(&["run", "--file", "e.env", "--", "sed", "-i", "s/invented/edited/", "e.env"]);

    let warned = ran.ok().err.contains("e.env was replaced while the program ran");
    assert!(warned, "{}", ran.err);
    assert!(sandbox.path("repo/e.env").exists());
}

#[test]
fn init_never_makes_production_the_default() {
    for (stages, expected) in
        [(vec!["prod", "test", "qa"], Some("default_stage = \"test\"")), (vec!["production"], None)]
    {
        let sandbox = Sandbox::new();
        let mut args = vec!["init", "--project", "lantern-shop"];
        stages.iter().for_each(|stage| args.extend(["--stage", stage]));
        sandbox.ssp(&args).ok();

        let file = sandbox.read("repo/.ssp.toml");
        let default = file.lines().find(|line| line.starts_with("default_stage"));
        assert_eq!(default, expected, "{file}");
    }
}
