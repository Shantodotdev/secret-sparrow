//! One run through the release binaries, which protect their processes in ways that debug builds
//! do not. `make test-installed` builds them and runs this.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test code")]

mod common;

use common::*;
use ssp_proto::{PROTOCOL_VERSION, types::*};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

const VALUE: &str = "invented-installed-value-6604";

struct Stopped(Child);

impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn program(name: &str, home: &Path) -> Command {
    let folder = PathBuf::from(std::env::var_os("SSP_BIN_DIR").expect("SSP_BIN_DIR is not set"));
    let mut command = Command::new(folder.join(name));
    command
        .env_clear()
        .env("HOME", home)
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", "/usr/bin:/bin")
        .current_dir(home);

    command
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs release binaries in SSP_BIN_DIR, see `make test-installed`"]
async fn the_release_binaries_work_together() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir(home.path().join("run")).unwrap();
    fs::set_permissions(home.path().join("run"), fs::Permissions::from_mode(0o700)).unwrap();
    let _agent = Stopped(program("sspd", home.path()).stderr(Stdio::null()).spawn().unwrap());
    let socket = home.path().join("run/secret-sparrow/sspd.sock");
    for _ in 0..100 {
        if socket.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let mut app = Conn::open(&socket).await;
    app.call(Hello { client: ClientKind::App, protocol: PROTOCOL_VERSION }).await.unwrap();
    let session = app.call(CreateVault { password: PASSWORD.into() }).await.unwrap();
    app.token = Some(session.token);
    let stages = vec!["dev".into()];
    let demo = AddProject { id: "demo".into(), name: "Demo".into(), origin: None, stages };
    app.call(demo).await.unwrap();
    app.call(SaveKey {
        project: "demo".into(),
        stage: "dev".into(),
        name: "API_KEY".into(),
        value: Some(VALUE.into()),
        note: String::new(),
        create: true,
    })
    .await
    .unwrap();

    fs::write(home.path().join(".ssp.toml"), "project = \"demo\"\n").unwrap();
    let run = program("ssp", home.path())
        .args(["run", "--", "/bin/sh", "-c", "echo \"[$API_KEY] ${#API_KEY}\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if let Some(approval) = app.call(ListApprovals {}).await.unwrap().first() {
            app.decide(approval.id, Decision::Once).await.unwrap();
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let output = tokio::task::spawn_blocking(|| run.wait_with_output().unwrap()).await.unwrap();
    let (out, err) = (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    );
    assert!(output.status.success(), "{out}{err}");
    assert!(out.trim_end().ends_with(&format!("] {}", VALUE.len())), "{out}");
    assert!(!out.contains(VALUE) && !err.contains(VALUE), "a value was printed");
}
