//! What the agent can learn about the process on the other end of the socket, read from `/proc`.
//!
//! All of it describes the process as it is now. It helps the user judge a request and keeps
//! honest tools apart, but it is no defence against malware running as the same user.

use ssp_core::files;
use std::{
    fs::{self, File, Metadata},
    io::Read,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

const MAX_COMMAND: u64 = 64 * 1024;
const MAX_ENVIRON: u64 = 4 * 1024 * 1024;
const MAX_STAT: u64 = 4096;
const MAX_GIT_POINTER: u64 = 4096;

/// Who is calling. A field is empty when `/proc` did not give it.
pub struct CallerFacts {
    /// The caller's process id.
    pub pid: u32,
    /// Its program. Ends in ` (deleted)` when the file was replaced since it started.
    pub executable: Option<PathBuf>,
    /// Its working folder.
    pub folder: Option<PathBuf>,
    /// The program that started it.
    pub parent_program: Option<PathBuf>,
    /// The command line of that program, at most 64 KiB of it.
    pub parent_command: Vec<String>,
    /// The process id of that program.
    pub parent_pid: Option<u32>,
}

fn process_path(pid: u32, name: &str) -> PathBuf {
    PathBuf::from(format!("/proc/{pid}/{name}"))
}

/// Reads at most `limit` bytes of a `/proc` file, whose size is not known in advance. The flag
/// says whether there was more.
fn read_process(pid: u32, name: &str, limit: u64) -> Option<(Vec<u8>, bool)> {
    let mut data = Vec::new();
    File::open(process_path(pid, name)).ok()?.take(limit + 1).read_to_end(&mut data).ok()?;
    let limit = usize::try_from(limit).ok()?;
    let cut = data.len() > limit;
    data.truncate(limit);

    Some((data, cut))
}

/// The parent from a `stat` line. The program name before it is in parentheses and may hold any
/// character, so the fields are counted from the last `)`.
fn parent_in_stat(stat: &[u8]) -> Option<u32> {
    let end = stat.iter().rposition(|byte| *byte == b')')?;
    let fields = std::str::from_utf8(stat.get(end + 1..)?).ok()?;

    fields.split_ascii_whitespace().nth(1)?.parse().ok().filter(|parent| *parent > 0)
}

fn split_command(data: &[u8]) -> Vec<String> {
    let data = data.strip_suffix(&[0]).unwrap_or(data);
    if data.is_empty() {
        return Vec::new();
    }

    data.split(|byte| *byte == 0).map(|word| String::from_utf8_lossy(word).into_owned()).collect()
}

/// Collects the facts about process `pid`.
pub fn identify(pid: i32) -> CallerFacts {
    let pid = u32::try_from(pid).unwrap_or(0);
    let link = |pid, name| fs::read_link(process_path(pid, name)).ok();
    let parent_pid = read_process(pid, "stat", MAX_STAT).and_then(|(s, _)| parent_in_stat(&s));

    CallerFacts {
        pid,
        executable: link(pid, "exe"),
        folder: link(pid, "cwd"),
        parent_program: parent_pid.and_then(|parent| link(parent, "exe")),
        parent_command: parent_pid
            .and_then(|parent| read_process(parent, "cmdline", MAX_COMMAND))
            .map(|(data, _)| split_command(&data))
            .unwrap_or_default(),
        parent_pid,
    }
}

/// Whether the caller is the installed CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliCheck {
    /// It runs the `ssp` beside this agent.
    Ours,
    /// It does not, for this reason.
    NotOurs(&'static str),
}

/// Checks that the caller runs the `ssp` file installed beside this agent, without libraries
/// forced into it through `LD_PRELOAD` or `LD_AUDIT`.
///
/// This stops a script that speaks the protocol itself from using a saved approval rule. It does
/// not stop a program of the same user that attaches to `ssp` with ptrace before `ssp` hardens
/// itself, changes how it is loaded in another way (such as `LD_LIBRARY_PATH`, which is common
/// on development machines and so allowed), or sends a request on a socket and then replaces
/// itself with `ssp`, so that the process id it connected with now runs the CLI.
pub fn check_cli(facts: &CallerFacts) -> CliCheck {
    let beside = fs::read_link("/proc/self/exe")
        .ok()
        .and_then(|own| own.parent().map(|folder| folder.join("ssp")));
    match beside {
        Some(cli) => check_against(facts.pid, &cli),
        None => CliCheck::NotOurs("the agent cannot find its own folder"),
    }
}

/// Whether [`check_cli`] accepts the caller.
pub fn is_our_cli(facts: &CallerFacts) -> bool {
    check_cli(facts) == CliCheck::Ours
}

fn same_file(one: &Metadata, other: &Metadata) -> bool {
    (one.dev(), one.ino()) == (other.dev(), other.ino())
}

fn check_against(pid: u32, cli: &Path) -> CliCheck {
    let Ok(expected) = fs::metadata(cli) else {
        return CliCheck::NotOurs("there is no ssp beside the agent");
    };
    // Following the link reaches the running file itself, whatever its path says now.
    let Ok(running) = fs::metadata(process_path(pid, "exe")) else {
        return CliCheck::NotOurs("its program cannot be read");
    };
    if !same_file(&running, &expected) {
        return CliCheck::NotOurs("it is not the ssp installed beside the agent");
    }

    match read_process(pid, "environ", MAX_ENVIRON) {
        Some((environ, false)) if !forces_libraries(&environ) => CliCheck::Ours,
        Some((_, false)) => CliCheck::NotOurs("LD_PRELOAD or LD_AUDIT is set for it"),
        _ => CliCheck::NotOurs("its environment cannot be read"),
    }
}

fn forces_libraries(environ: &[u8]) -> bool {
    environ.split(|byte| *byte == 0).any(|entry| {
        [b"LD_PRELOAD=".as_slice(), b"LD_AUDIT="]
            .iter()
            .any(|name| entry.strip_prefix(*name).is_some_and(|value| !value.is_empty()))
    })
}

/// What an approval rule for a command run in `folder` is tied to.
///
/// In a git repository this is its `.git` folder, the same for all its linked worktrees. A `.git`
/// file only counts as a worktree when the repository itself points back to it, because anyone
/// can write such a file and name another repository in it. Outside a repository it is the
/// nearest folder with a `.ssp.toml`, not looking above the home folder, or else the folder.
pub fn root_of(folder: &Path) -> PathBuf {
    let home = std::env::var_os("HOME").and_then(|home| fs::canonicalize(home).ok());

    root_within(folder, home.as_deref())
}

fn root_within(folder: &Path, home: Option<&Path>) -> PathBuf {
    let Ok(folder) = fs::canonicalize(folder) else {
        return folder.to_owned();
    };

    for directory in folder.ancestors() {
        let dot_git = directory.join(".git");
        let Ok(info) = fs::symlink_metadata(&dot_git) else {
            continue;
        };
        // A link or someone else's entry is not trusted, and neither is anything above it.
        if info.uid() != files::own_uid() || info.is_symlink() {
            break;
        }
        if info.is_dir() {
            return dot_git;
        }
        if info.is_file() {
            return main_repository(&dot_git).unwrap_or_else(|| directory.to_owned());
        }
        break;
    }

    project_folder(&folder, home).unwrap_or(folder)
}

/// The common `.git` folder of the linked worktree that `dot_git` belongs to, if it is one.
fn main_repository(dot_git: &Path) -> Option<PathBuf> {
    let worktree = dot_git.parent()?;
    let git_dir = pointed_path(dot_git, b"gitdir: ", worktree)?;
    let common = pointed_path(&git_dir.join("commondir"), b"", &git_dir)?;
    let back = pointed_path(&git_dir.join("gitdir"), b"", &git_dir)?;

    // git keeps a worktree's folder inside the repository. Without this check a forger could
    // point to a folder of their own that names another repository as its common one.
    let inside = git_dir.parent() == Some(common.join("worktrees").as_path());
    let owned =
        fs::metadata(&common).is_ok_and(|info| info.is_dir() && info.uid() == files::own_uid());

    (inside && owned && back == dot_git).then_some(common)
}

/// Reads a one-line path after `prefix` from a small file and resolves it against `base`.
fn pointed_path(file: &Path, prefix: &[u8], base: &Path) -> Option<PathBuf> {
    let data = files::read_limited(file, MAX_GIT_POINTER).ok()?;
    let mut line = data.strip_prefix(prefix)?;
    while let Some(rest) = line.strip_suffix(b"\n").or_else(|| line.strip_suffix(b"\r")) {
        line = rest;
    }
    if line.is_empty() || line.contains(&b'\n') {
        return None;
    }

    fs::canonicalize(base.join(std::ffi::OsStr::from_bytes(line))).ok()
}

fn project_folder(folder: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let own =
        |path: &Path| fs::symlink_metadata(path).ok().filter(|info| info.uid() == files::own_uid());

    for directory in folder.ancestors() {
        own(directory)?;
        if own(&directory.join(".ssp.toml")).is_some_and(|info| info.is_file()) {
            return Some(directory.to_owned());
        }
        if Some(directory) == home {
            break;
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::symlink,
        process::{Child, Command, Stdio},
    };

    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn sleeper(variables: &[(&str, &str)]) -> Running {
        let child = Command::new("sleep")
            .arg("60")
            .envs(variables.iter().copied())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // `spawn` can return while exec is still setting up the new environment.
        let environ = process_path(child.id(), "environ");
        while fs::read(&environ).is_ok_and(|data| data.is_empty()) {
            std::thread::yield_now();
        }

        Running(child)
    }

    #[test]
    fn facts_name_the_process_and_the_program_that_started_it() {
        let child = sleeper(&[]);
        let facts = identify(i32::try_from(child.0.id()).unwrap());

        assert_eq!(facts.pid, child.0.id());
        assert!(facts.executable.unwrap().ends_with("sleep"));
        assert_eq!(facts.folder, Some(std::env::current_dir().unwrap()));
        assert_eq!(facts.parent_pid, Some(std::process::id()));
        assert_eq!(facts.parent_program, Some(std::env::current_exe().unwrap()));
        assert!(!facts.parent_command.is_empty());
    }

    #[test]
    fn a_process_name_cannot_fake_the_parent() {
        let stat = b"42 (a) S 1 (b\n) ) R 7 42 42 0";
        assert_eq!(parent_in_stat(stat), Some(7));
        assert_eq!(parent_in_stat(b"42 (cut"), None);
        assert_eq!(parent_in_stat(b"42 (x)"), None);
    }

    #[test]
    fn only_the_expected_program_without_forced_libraries_passes() {
        let plain = sleeper(&[("LD_LIBRARY_PATH", "/nonexistent"), ("LD_PRELOAD", "")]);
        let cli = fs::read_link(process_path(plain.0.id(), "exe")).unwrap();

        assert_eq!(check_against(plain.0.id(), &cli), CliCheck::Ours);
        assert_ne!(check_against(std::process::id(), &cli), CliCheck::Ours);
        for name in ["LD_PRELOAD", "LD_AUDIT"] {
            let forced = sleeper(&[(name, "/nonexistent.so")]);
            assert_eq!(
                check_against(forced.0.id(), &cli),
                CliCheck::NotOurs("LD_PRELOAD or LD_AUDIT is set for it")
            );
        }
        assert_ne!(check_against(0, &cli), CliCheck::Ours);
        assert!(!is_our_cli(&identify(i32::try_from(plain.0.id()).unwrap())));
    }

    fn git(folder: &Path, arguments: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid"])
            .args(["-c", "protocol.file.allow=always"])
            .args(arguments)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_DIR")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    fn repository(base: &Path, name: &str) -> PathBuf {
        let path = base.join(name);
        fs::create_dir(&path).unwrap();
        git(&path, &["init", "-q"]);
        git(&path, &["commit", "-q", "--allow-empty", "-m", "start"]);

        path
    }

    fn folder() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = fs::canonicalize(folder.path()).unwrap();

        (folder, path)
    }

    fn root(path: &Path) -> PathBuf {
        root_within(path, None)
    }

    #[test]
    fn a_repository_and_its_worktrees_share_one_root() {
        let (_guard, base) = folder();
        let main = repository(&base, "main");
        git(&main, &["worktree", "add", "-q", "../linked"]);
        let deep = base.join("linked/a/b");
        fs::create_dir_all(&deep).unwrap();

        assert_eq!(root(&main), main.join(".git"));
        assert_eq!(root(&base.join("linked")), main.join(".git"));
        assert_eq!(root(&deep), main.join(".git"));
    }

    #[test]
    fn a_forged_git_file_cannot_borrow_another_repository() {
        let (_guard, base) = folder();
        let main = repository(&base, "main");
        git(&main, &["worktree", "add", "-q", "../linked"]);
        let evil = base.join("evil");
        fs::create_dir(&evil).unwrap();
        let claim = |target: &Path| {
            fs::write(evil.join(".git"), format!("gitdir: {}\n", target.display())).unwrap();
        };

        // Another worktree's folder, which points back to that worktree and not to this one.
        claim(&main.join(".git/worktrees/linked"));
        assert_eq!(root(&evil), evil);
        // The repository itself.
        claim(&main.join(".git"));
        assert_eq!(root(&evil), evil);
        // An own folder that names the repository and points back correctly.
        let fake = evil.join("fake");
        fs::create_dir(&fake).unwrap();
        fs::write(fake.join("commondir"), format!("{}\n", main.join(".git").display())).unwrap();
        fs::write(fake.join("gitdir"), format!("{}\n", evil.join(".git").display())).unwrap();
        claim(&fake);
        assert_eq!(root(&evil), evil);
        // Garbage and an oversized file.
        fs::write(evil.join(".git"), "gitdir: \n").unwrap();
        assert_eq!(root(&evil), evil);
        fs::write(evil.join(".git"), "x".repeat(10_000)).unwrap();
        assert_eq!(root(&evil), evil);
    }

    #[test]
    fn a_submodule_and_a_linked_git_folder_are_not_the_outer_repository() {
        let (_guard, base) = folder();
        let library = repository(&base, "library");
        let main = repository(&base, "main");
        git(&main, &["submodule", "add", "-q", library.to_str().unwrap(), "sub"]);

        assert_eq!(root(&main.join("sub")), main.join("sub"));

        let linked = main.join("nested");
        fs::create_dir(&linked).unwrap();
        symlink(library.join(".git"), linked.join(".git")).unwrap();
        assert_eq!(root(&linked), linked);
    }

    #[test]
    fn outside_git_the_nearest_project_file_up_to_home_counts() {
        let (_guard, base) = folder();
        let home = base.join("home");
        let deep = home.join("project/src");
        fs::create_dir_all(&deep).unwrap();
        fs::write(base.join(".ssp.toml"), "").unwrap();

        assert_eq!(root_within(&deep, Some(&home)), deep);
        fs::write(home.join("project/.ssp.toml"), "").unwrap();
        assert_eq!(root_within(&deep, Some(&home)), home.join("project"));
        assert_eq!(root_within(Path::new("/nonexistent/x"), None), Path::new("/nonexistent/x"));
    }
}
