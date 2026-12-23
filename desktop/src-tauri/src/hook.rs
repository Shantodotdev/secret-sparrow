//! The Claude Code guard hook, which `ssp` next to this program installs and removes.

use serde::{Deserialize, Serialize};
use ssp_proto::{ErrorCode, ProtoError};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

const MAX_OUTPUT: u64 = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(10);

/// Whether the hook is in the user's settings.
#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct HookStatus {
    installed: bool,
    settings_path: String,
}

/// What to do with the hook.
#[derive(Clone, Copy)]
pub enum Action {
    Status,
    Install,
    Remove,
}

/// Runs `ssp install-hook` from the folder `programs`.
pub async fn run(programs: Option<&Path>, action: Action) -> Result<HookStatus, ProtoError> {
    let program = programs.ok_or_else(failed)?.join("ssp");
    let flag = match action {
        Action::Status => Some("--status"),
        Action::Install => None,
        Action::Remove => Some("--remove"),
    };
    let task = tokio::task::spawn_blocking(move || output(&program, flag));
    let output = tokio::time::timeout(PATIENCE, task).await.map_err(|_| failed())?;

    parse(&output.map_err(|_| failed())??)
}

fn output(program: &Path, flag: Option<&str>) -> Result<Vec<u8>, ProtoError> {
    let mut child = Command::new(program)
        .arg("install-hook")
        .args(flag)
        .arg("--json")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;

    let mut text = Vec::new();
    let read = child.stdout.take().map(|out| out.take(MAX_OUTPUT).read_to_end(&mut text));
    let status = child.wait().map_err(|_| failed())?;
    if !matches!(read, Some(Ok(_))) || !status.success() {
        return Err(failed());
    }

    Ok(text)
}

fn parse(output: &[u8]) -> Result<HookStatus, ProtoError> {
    serde_json::from_slice(output).map_err(|_| failed())
}

fn failed() -> ProtoError {
    ProtoError::new(ErrorCode::Io, "the hook could not be checked or changed, run ssp install-hook")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[tokio::test]
    async fn the_answer_of_ssp_is_read_and_a_failure_is_one() {
        let folder = tempfile::tempdir().unwrap();
        let script = folder.path().join("ssp");
        let text = r#"#!/bin/sh
[ "$*" = "install-hook --remove --json" ] && exit 1
echo '{"installed":true,"settings_path":"/invented/settings.json"}'
"#;
        fs::write(&script, text).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();

        let status = run(Some(folder.path()), Action::Status).await.unwrap();
        assert!(status.installed);
        assert!(run(Some(folder.path()), Action::Remove).await.is_err());
    }
}
