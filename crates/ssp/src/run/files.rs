//! The env file of `--file`: kept in memory, linked where the tool looks for it, and removed with
//! the run.

use super::RunError;
use nix::{
    sys::statfs::{TMPFS_MAGIC, statfs},
    unistd::getpid,
};
use ssp_core::files::{own_uid, private_dir, read_limited};
use ssp_proto::{path::runtime_dir, types::NamedValue};
use std::{
    ffi::OsStr,
    fs::{self, OpenOptions, Permissions},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

const FOLDER_PREFIX: &str = "run-";

/// Records where the link was made, so a later run can remove it.
const LINK_RECORD: &str = ".ssp-link";

/// An env file and the link to it. Both are removed when this is dropped.
pub struct EnvFile {
    folder: PathBuf,
    target: PathBuf,
    link: PathBuf,
}

impl EnvFile {
    /// Writes the values to a private file and links it at `path`.
    ///
    /// Fails when anything exists at `path`: nothing there is ever overwritten or followed.
    pub fn create(path: &Path, values: &[NamedValue]) -> Result<Self, RunError> {
        let runtime = runtime_dir().map_err(|error| RunError::EnvFile(error.to_string()))?;

        Self::create_in(&runtime, path, values)
    }

    fn create_in(runtime: &Path, path: &Path, values: &[NamedValue]) -> Result<Self, RunError> {
        let failed = |what: &str, error: io::Error| {
            RunError::EnvFile(format!("could not {what} {}: {error}", path.display()))
        };
        let link = std::path::absolute(path).map_err(|error| failed("resolve", error))?;
        let name = link
            .file_name()
            .filter(|name| *name != OsStr::new(LINK_RECORD))
            .ok_or_else(|| RunError::EnvFile("--file needs the name of a file".into()))?;

        private_dir(runtime).map_err(|error| RunError::EnvFile(error.to_string()))?;
        remove_stale_link(&link, runtime);
        if fs::symlink_metadata(&link).is_ok() {
            return Err(RunError::EnvFile(format!(
                "{} already exists, and ssp never overwrites it. Remove it, or give --file a \
                 name that is free",
                path.display()
            )));
        }

        let started = start_time(getpid().as_raw()).unwrap_or(0);
        let folder = tempfile::Builder::new()
            .prefix(&format!("{FOLDER_PREFIX}{}-{started}-", getpid()))
            .permissions(Permissions::from_mode(0o700))
            .tempdir_in(runtime)
            .map_err(|error| failed("make a folder for", error))?
            .keep();
        let file = Self { target: folder.join(name), folder, link };
        if statfs(&file.folder).map_or(true, |info| info.filesystem_type() != TMPFS_MAGIC) {
            eprintln!(
                "ssp: warning: {} is not kept in memory only, so the env file may reach the disk",
                runtime.display()
            );
        }

        write_new(&file.target, &contents(values)).map_err(|error| failed("write", error))?;
        write_new(&file.folder.join(LINK_RECORD), file.link.as_os_str().as_bytes())
            .map_err(|error| failed("record", error))?;
        symlink(&file.target, &file.link).map_err(|error| failed("create", error))?;

        Ok(file)
    }

    /// The real file.
    pub fn target(&self) -> &Path {
        &self.target
    }
}

impl Drop for EnvFile {
    fn drop(&mut self) {
        // The link is removed only while it is still ours. Anything else there is left alone.
        if fs::read_link(&self.link).is_ok_and(|target| target == self.target) {
            let _ = fs::remove_file(&self.link);
        } else if fs::symlink_metadata(&self.link).is_ok() {
            eprintln!(
                "ssp: warning: {} was replaced while the program ran. It may hold real values: \
                 check it and delete it.",
                self.link.display()
            );
        }
        if let Err(error) = fs::remove_dir_all(&self.folder) {
            eprintln!("ssp: warning: could not remove {}: {error}", self.folder.display());
        }
    }
}

fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(data)
}

/// The file's text, readable by docker compose and the common dotenv libraries.
///
/// Single quotes keep every character as it is for all of them. A value that holds `'`, a
/// carriage return or ends in `\` needs double quotes with escapes, which docker compose reads
/// back exactly; some libraries keep the backslash before `"`, `$` and `\`.
fn contents(values: &[NamedValue]) -> Zeroizing<Vec<u8>> {
    // Large enough for every escape, so the buffer never moves and leaves a copy behind.
    let size = values.iter().map(|v| v.name.len() + v.value.expose().len() * 2 + 4).sum();
    let mut out = Zeroizing::new(Vec::with_capacity(size));
    for value in values {
        let text = value.value.expose();
        out.extend_from_slice(value.name.as_bytes());
        out.push(b'=');
        if !text.contains(['\'', '\r']) && !text.ends_with('\\') {
            out.push(b'\'');
            out.extend_from_slice(text.as_bytes());
            out.push(b'\'');
        } else {
            out.push(b'"');
            for byte in text.bytes() {
                match byte {
                    b'\\' | b'"' | b'$' => out.extend_from_slice(&[b'\\', byte]),
                    b'\n' => out.extend_from_slice(b"\\n"),
                    b'\r' => out.extend_from_slice(b"\\r"),
                    _ => out.push(byte),
                }
            }
            out.push(b'"');
        }
        out.push(b'\n');
    }

    out
}

/// Removes a link into a run folder that no longer exists, as a reboot leaves it.
fn remove_stale_link(link: &Path, runtime: &Path) {
    let Ok(target) = fs::read_link(link) else { return };
    let ours = target
        .strip_prefix(runtime)
        .is_ok_and(|inside| inside.as_os_str().as_bytes().starts_with(FOLDER_PREFIX.as_bytes()));
    if ours && !target.exists() {
        let _ = fs::remove_file(link);
    }
}

/// Removes what an `ssp` that was killed left behind.
pub fn sweep() {
    if let Ok(runtime) = runtime_dir() {
        sweep_in(&runtime);
    }
}

fn sweep_in(runtime: &Path) {
    let Ok(entries) = fs::read_dir(runtime) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some((pid, started)) = name.to_str().and_then(owner) else { continue };
        if start_time(pid) == Some(started) {
            continue;
        }
        let folder = entry.path();
        let own = fs::symlink_metadata(&folder).is_ok_and(|i| i.is_dir() && i.uid() == own_uid());
        if !own {
            continue;
        }

        if let Ok(record) = read_limited(&folder.join(LINK_RECORD), 8192) {
            let link = Path::new(OsStr::from_bytes(&record));
            if fs::read_link(link).is_ok_and(|target| target.parent() == Some(&folder)) {
                let _ = fs::remove_file(link);
            }
        }
        let _ = fs::remove_dir_all(&folder);
    }
}

/// The process that made a run folder, from its name.
fn owner(name: &str) -> Option<(i32, u64)> {
    let mut parts = name.strip_prefix(FOLDER_PREFIX)?.split('-');

    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// When a process started, which tells it apart from a later one with the same id.
fn start_time(pid: i32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, fields) = stat.rsplit_once(')')?;

    fields.split_whitespace().nth(19)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn value(name: &str, text: &str) -> NamedValue {
        NamedValue { name: name.to_owned(), value: text.into() }
    }

    const HARD: [&str; 12] = [
        "plain-invented",
        "",
        "with space # not a comment",
        "$HOME ${X} $(id) `id`",
        "double \" quote",
        "single ' quote",
        "both ' and \" and $VAR and \\n",
        "line one\nline two\n",
        "crlf\r\nend",
        "trailing backslash\\",
        "back\\slash \\n \\t",
        " padded\t= é ",
    ];

    fn hard_values() -> Vec<NamedValue> {
        HARD.iter().enumerate().map(|(i, text)| value(&format!("K{i}"), text)).collect()
    }

    #[test]
    fn docker_compose_reads_the_values_back() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("values.env"), contents(&hard_values()).as_slice()).unwrap();
        fs::write(
            folder.path().join("compose.yaml"),
            "services:\n  a:\n    image: none\n    env_file: values.env\n",
        )
        .unwrap();
        let Ok(output) = Command::new("docker")
            .args(["compose", "config", "--format", "json"])
            .current_dir(folder.path())
            .output()
        else {
            eprintln!("skipped: no docker");
            return;
        };
        if !output.status.success() {
            eprintln!("skipped: docker compose does not work here");
            return;
        }

        let config: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        for (i, text) in HARD.iter().enumerate() {
            // `config` writes a `$` twice, to be read as a compose file again.
            let got = config["services"]["a"]["environment"][format!("K{i}")].as_str().unwrap();
            assert_eq!(got.replace("$$", "$"), *text, "K{i}");
        }
    }

    #[test]
    fn bun_reads_single_quoted_values_back() {
        let folder = tempfile::tempdir().unwrap();
        let simple: Vec<NamedValue> = hard_values()
            .into_iter()
            .filter(|v| !v.value.expose().contains(['\'', '\r']))
            .filter(|v| !v.value.expose().ends_with('\\'))
            .collect();
        fs::write(folder.path().join("values.env"), contents(&simple).as_slice()).unwrap();
        let Ok(output) = Command::new("bun")
            .env_clear()
            .args(["--env-file=values.env", "-e", "console.log(JSON.stringify(process.env))"])
            .current_dir(folder.path())
            .output()
        else {
            eprintln!("skipped: no bun");
            return;
        };

        let env: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        for item in simple {
            assert_eq!(env[&item.name].as_str(), Some(item.value.expose()), "{}", item.name);
        }
    }

    #[test]
    fn the_file_is_private_and_both_it_and_the_link_go_away() {
        let (runtime, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let link = project.path().join(".env");
        let values = [value("A", "invented-value")];

        let file = EnvFile::create_in(runtime.path(), &link, &values).unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "A='invented-value'\n");
        let target = file.target().to_owned();
        assert_eq!(fs::metadata(&target).unwrap().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(target.parent().unwrap()).unwrap().mode() & 0o777, 0o700);
        drop(file);

        assert!(fs::symlink_metadata(&link).is_err());
        assert_eq!(fs::read_dir(runtime.path()).unwrap().count(), 0);
    }

    #[test]
    fn what_is_already_there_is_never_touched() {
        let (runtime, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let link = project.path().join(".env");
        let values = [value("A", "invented-value")];
        let victim = project.path().join("victim");

        fs::write(&link, "mine").unwrap();
        assert!(EnvFile::create_in(runtime.path(), &link, &values).is_err());
        assert_eq!(fs::read_to_string(&link).unwrap(), "mine");

        fs::remove_file(&link).unwrap();
        symlink(&victim, &link).unwrap();
        assert!(EnvFile::create_in(runtime.path(), &link, &values).is_err());
        assert!(!victim.exists());
        assert_eq!(fs::read_link(&link).unwrap(), victim);
        assert_eq!(fs::read_dir(runtime.path()).unwrap().count(), 0);

        // A link someone put in place of ours stays.
        fs::remove_file(&link).unwrap();
        let file = EnvFile::create_in(runtime.path(), &link, &values).unwrap();
        fs::remove_file(&link).unwrap();
        fs::write(&link, "new").unwrap();
        drop(file);
        assert_eq!(fs::read_to_string(&link).unwrap(), "new");
    }

    #[test]
    fn a_link_left_by_a_reboot_is_replaced() {
        let (runtime, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let link = project.path().join(".env");
        symlink(runtime.path().join("run-1-2-gone/.env"), &link).unwrap();

        let file = EnvFile::create_in(runtime.path(), &link, &[value("A", "invented")]).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), file.target());
    }

    #[test]
    fn the_sweep_removes_only_what_a_dead_process_left() {
        let (runtime, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let values = [value("A", "invented-value")];
        let live = EnvFile::create_in(runtime.path(), &project.path().join("a"), &values).unwrap();

        // A folder of a process that is gone: same id as ours, other start time.
        let dead = runtime.path().join(format!("run-{}-1-abc", getpid()));
        fs::create_dir(&dead).unwrap();
        fs::write(dead.join(".env"), "A='invented'").unwrap();
        let link = project.path().join("b");
        symlink(dead.join(".env"), &link).unwrap();
        fs::write(dead.join(LINK_RECORD), link.as_os_str().as_bytes()).unwrap();

        sweep_in(runtime.path());

        assert!(!dead.exists());
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(live.target().exists());
    }
}
