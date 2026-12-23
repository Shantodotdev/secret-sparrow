//! A fake agent that speaks `ssp-proto` on a socket in a temporary folder, and a sandbox to run
//! `ssp` in.

#![allow(dead_code, reason = "each test file uses its own part")]
#![allow(clippy::unwrap_used, reason = "a helper that cannot set up fails the test")]

use ssp_core::{Id, model::Stage};
use ssp_proto::{
    PROTOCOL_VERSION, Request, RequestFrame, Response, ResponseFrame,
    error::ProtoError,
    frame::{self, MAX_REQUEST_LEN, MAX_RESPONSE_LEN},
    types::*,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Arc, Mutex},
    thread,
};
use tokio::net::UnixListener;

pub type Answer = Result<Response, ProtoError>;
type Handler = dyn Fn(&Request) -> Answer + Send + Sync;

#[derive(Default)]
pub struct Seen {
    pub requests: Vec<Request>,
    pub disconnects: usize,
}

pub struct Sandbox {
    pub root: tempfile::TempDir,
    pub seen: Arc<Mutex<Seen>>,
}

impl Sandbox {
    /// A sandbox without an agent.
    pub fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for folder in ["run/secret-sparrow", "home", "state", "bin", "repo/.git"] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        // Stands in for systemd, so no test ever starts a real service.
        let systemctl = root.path().join("bin/systemctl");
        let log = root.path().join("systemctl.log");
        fs::write(&systemctl, format!("#!/bin/sh\necho \"$@\" >> {}\nexit 1\n", log.display()))
            .unwrap();
        fs::set_permissions(&systemctl, fs::Permissions::from_mode(0o755)).unwrap();

        Self { root, seen: Arc::default() }
    }

    /// A sandbox whose agent answers with `handler`. Hello is answered for it.
    pub fn with_agent(handler: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Self {
        let sandbox = Self::new();
        let listener =
            std::os::unix::net::UnixListener::bind(sandbox.path("run/secret-sparrow/sspd.sock"))
                .unwrap();
        listener.set_nonblocking(true).unwrap();
        let (seen, handler): (_, Arc<Handler>) = (sandbox.seen.clone(), Arc::new(handler));

        thread::spawn(move || {
            let runtime =
                tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            runtime.block_on(async move {
                let listener = UnixListener::from_std(listener).unwrap();
                loop {
                    let (stream, _) = listener.accept().await.unwrap();
                    tokio::spawn(serve(stream, seen.clone(), handler.clone()));
                }
            });
        });

        sandbox
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.root.path().join(relative)
    }

    pub fn write(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).unwrap()
    }

    /// `ssp` in the folder `cwd` of the sandbox, with nothing of the real environment.
    pub fn command(&self, cwd: &str, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ssp"));
        command
            .args(args)
            .current_dir(self.path(cwd))
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", self.path("bin").display()))
            .env("HOME", self.path("home"))
            .env("SHELL", "/bin/sh")
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("XDG_STATE_HOME", self.path("state"))
            .stdin(Stdio::null());
        command
    }

    pub fn ssp(&self, args: &[&str]) -> Ran {
        self.ssp_in("repo", args)
    }

    pub fn ssp_in(&self, cwd: &str, args: &[&str]) -> Ran {
        Ran::from(self.command(cwd, args).output().unwrap())
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.seen.lock().unwrap().requests.iter().map(Request::name).collect()
    }
}

async fn serve(mut stream: tokio::net::UnixStream, seen: Arc<Mutex<Seen>>, handler: Arc<Handler>) {
    loop {
        let Ok(frame) = frame::read::<RequestFrame>(&mut stream, MAX_REQUEST_LEN).await else {
            break;
        };
        let result = match &frame.request {
            Request::Hello(_) => Ok(Response::Hello(Welcome {
                version: "0.0.0-fake".to_owned(),
                protocol: PROTOCOL_VERSION,
            })),
            request => handler(request),
        };
        if !matches!(frame.request, Request::Hello(_)) {
            seen.lock().unwrap().requests.push(frame.request);
        }
        let response = ResponseFrame { id: frame.id, result };
        if frame::write(&mut stream, &response, MAX_RESPONSE_LEN).await.is_err() {
            break;
        }
    }
    seen.lock().unwrap().disconnects += 1;
}

pub struct Ran {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl From<Output> for Ran {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

impl Ran {
    #[track_caller]
    pub fn ok(&self) -> &Self {
        assert_eq!(self.code, Some(0), "stdout: {}\nstderr: {}", self.out, self.err);
        self
    }

    /// Fails when any of the values shows in the output.
    #[track_caller]
    pub fn hides(&self, values: &[&str]) -> &Self {
        for value in values {
            assert!(!self.out.contains(value), "value on stdout: {}", self.out);
            assert!(!self.err.contains(value), "value on stderr: {}", self.err);
        }
        self
    }
}

pub fn key(stage: &str, name: &str, length: u32, fingerprint: Option<&str>) -> MaskedKey {
    MaskedKey {
        id: Id::from_bytes([0; 16]),
        stage: stage.to_owned(),
        name: name.to_owned(),
        prefix: None,
        length,
        fingerprint: fingerprint.map(str::to_owned),
        note: String::new(),
        created_at: 0,
        rotated_at: 1_798_000_000_000,
        updated_at: 0,
    }
}

/// An answer to `ListKeys` for the project `lantern-shop` with the stages `dev` and `prod`.
pub fn listing(keys: Vec<MaskedKey>) -> Answer {
    Ok(Response::ListKeys(vec![KeyListing {
        id: "lantern-shop".to_owned(),
        name: "Lantern shop".to_owned(),
        stages: vec![Stage::new("dev"), Stage::new("prod")],
        keys,
    }]))
}

pub fn granted(values: &[(&str, &str)]) -> Answer {
    Ok(Response::RunEnv(grant(values)))
}

pub fn grant(values: &[(&str, &str)]) -> RunReply {
    RunReply::Granted(GrantedRun {
        project: "lantern-shop".to_owned(),
        stage: "dev".to_owned(),
        values: values
            .iter()
            .map(|(name, value)| NamedValue { name: (*name).to_owned(), value: (*value).into() })
            .collect(),
        unmasked: false,
    })
}

pub fn waiting(reason: WaitReason) -> RunReply {
    RunReply::Waiting(Waiting { ticket: Id::from_bytes([1; 16]), reason })
}

pub fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Demo", "-c", "user.email=demo@example.test"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(status.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&status.stderr));
}

pub const PROJECT_FILE: &str = "project = \"lantern-shop\"\n\n[stages.dev]\nkeys = [\"DATABASE_URL\", \"PORT\"]\n\n[stages.prod]\nkeys = [\"DATABASE_URL\"]\n";
