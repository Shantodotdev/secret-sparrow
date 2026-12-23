//! Which commands a saved approval covers.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// The commands an approval covers. The first word is always the program's absolute path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum CommandScope {
    /// Commands that begin with these words, whatever follows.
    StartsWith(Vec<String>),
    /// Only this exact command.
    Exactly(Vec<String>),
}

/// Programs that run whatever their arguments say, so approving their first argument would
/// approve anything.
const RUNS_ANYTHING: [&str; 53] = [
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "csh",
    "tcsh",
    "busybox",
    "env",
    "sudo",
    "doas",
    "su",
    "nohup",
    "setsid",
    "timeout",
    "time",
    "nice",
    "ionice",
    "stdbuf",
    "xargs",
    "watch",
    "script",
    "strace",
    "ltrace",
    "gdb",
    "eval",
    "ssh",
    "find",
    "parallel",
    "awk",
    "flock",
    "unbuffer",
    "taskset",
    "chrt",
    "direnv",
    "xvfb-run",
    "dbus-run-session",
    "valgrind",
    "systemd-run",
    "unshare",
    "nsenter",
    "chroot",
    "setpriv",
    "runuser",
    "prlimit",
    "numactl",
    "perf",
    "entr",
    "watchexec",
    "tmux",
    "screen",
    "socat",
];

/// First arguments that only mean something together with the next one, as in `bun run dev`.
const TAKES_A_NAME: [&str; 8] = ["run", "exec", "x", "dlx", "compose", "tool", "task", "script"];

/// Programs whose first argument is a program to run.
const RUNNERS: [&str; 5] = ["npx", "bunx", "pnpx", "uvx", "pipx"];

/// Programs that run the script named next, so a scope without that name covers any script.
const INTERPRETERS: [&str; 10] =
    ["node", "bun", "deno", "tsx", "ts-node", "ruby", "perl", "php", "uv", "java"];

/// Programs that run a command in a container, which follows the container's name.
const CONTAINERS: [&str; 6] =
    ["docker", "docker-compose", "podman", "podman-compose", "nerdctl", "kubectl"];

impl CommandScope {
    /// The widest scope a saved rule may give this command.
    ///
    /// Normally that is the program and its first argument, such as `bun dev`. With `run` and
    /// similar words it takes in the script's name too, and what follows an interpreter that is
    /// run that way. A shell, a wrapper such as `env`, a command in a container, a command
    /// without arguments, and one whose first arguments are options (`node -e …`) are covered
    /// exactly as they are and nothing else.
    pub fn of(argv: &[String]) -> Self {
        match scope_words(argv, 0) {
            Some(words) => Self::StartsWith(argv.iter().take(words).cloned().collect()),
            None => Self::Exactly(argv.to_vec()),
        }
    }

    /// Whether the scope covers this command.
    pub fn covers(&self, argv: &[String]) -> bool {
        match self {
            Self::StartsWith(words) => argv.starts_with(words),
            Self::Exactly(words) => argv == words,
        }
    }

    /// The words of the scope.
    pub fn words(&self) -> &[String] {
        match self {
            Self::StartsWith(words) | Self::Exactly(words) => words,
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let words = self.words();
        if !words.first().is_some_and(|program| program.starts_with('/')) {
            return Err(Error::invalid("the command's program is not an absolute path"));
        }
        if words.iter().map(String::len).sum::<usize>() > 64 * 1024 {
            return Err(Error::invalid("the command is too long to save"));
        }

        Ok(())
    }
}

/// How many words name what the program at `start` does. None when only the whole command does.
fn scope_words(argv: &[String], start: usize) -> Option<usize> {
    let plain = |index: usize| {
        argv.get(index)
            .map(String::as_str)
            .filter(|word| !word.is_empty() && !word.starts_with('-'))
    };
    let program = base_name(argv.get(start)?);
    let mut at = start + 1;
    let mut word = plain(at)?;
    if RUNS_ANYTHING.contains(&program) {
        return None;
    }

    let mut names_a_program = RUNNERS.contains(&program);
    while TAKES_A_NAME.contains(&word) {
        if CONTAINERS.contains(&program) && word != "compose" {
            return None;
        }
        at += 1;
        word = plain(at)?;
        names_a_program = true;
    }

    let name = base_name(word);
    let runs_more =
        RUNS_ANYTHING.contains(&name) || INTERPRETERS.contains(&name) || name.starts_with("python");
    if names_a_program && runs_more { scope_words(argv, at) } else { Some(at + 1) }
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(command: &str) -> Vec<String> {
        command.split(' ').map(str::to_owned).collect()
    }

    fn covered(approved: &str, asked: &str) -> bool {
        CommandScope::of(&argv(approved)).covers(&argv(asked))
    }

    #[test]
    fn a_normal_command_is_covered_with_other_later_arguments() {
        assert!(covered("/bin/bun dev", "/bin/bun dev --port 4000"));
        assert!(covered("/bin/cargo test", "/bin/cargo test parser"));
        assert!(!covered("/bin/bun dev", "/bin/bun build"));
        assert!(!covered("/bin/bun dev", "/tmp/bun dev"));
        assert!(!covered("/bin/bun dev", "/bin/bun"));
    }

    #[test]
    fn run_covers_only_the_named_script() {
        assert!(covered("/bin/bun run dev", "/bin/bun run dev --host"));
        assert!(!covered("/bin/bun run dev", "/bin/bun run print-env"));
        assert!(!covered("/bin/bun run", "/bin/bun run anything"));
        assert!(!covered("/bin/bun run --silent dev", "/bin/bun run --silent other"));
    }

    #[test]
    fn a_program_that_is_run_by_another_is_named_with_its_script() {
        for (approved, asked) in [
            ("/bin/uv tool run black", "/bin/uv tool run other"),
            ("/bin/uv run python app.py", "/bin/uv run python print_env.py"),
            ("/bin/uv run python3.12 app.py", "/bin/uv run python3.12 -c x"),
            ("/bin/npx tsx app.ts", "/bin/npx tsx print-env.ts"),
            ("/bin/pnpm exec env bun", "/bin/pnpm exec env printenv"),
            ("/bin/docker compose run web", "/bin/docker compose run web env"),
            ("/bin/docker compose run web", "/bin/docker compose run --rm db env"),
            ("/bin/flock /tmp/l bun dev", "/bin/flock /tmp/l printenv"),
            ("/bin/unbuffer bun dev", "/bin/unbuffer bun print-env.js"),
        ] {
            assert!(covered(approved, approved), "{approved}");
            assert!(!covered(approved, asked), "{approved} must not cover {asked}");
        }
        assert!(covered("/bin/uv run python app.py", "/bin/uv run python app.py --port 1"));
        assert!(covered("/bin/docker compose up", "/bin/docker compose up -d"));
    }

    #[test]
    fn commands_that_run_anything_are_covered_exactly() {
        for (approved, asked) in [
            ("/bin/sh script.sh", "/bin/sh script.sh extra"),
            ("/usr/bin/env bun", "/usr/bin/env bun dev"),
            ("/bin/node -e 1", "/bin/node -e 2"),
            ("/usr/bin/printenv", "/usr/bin/printenv HOME"),
            ("/usr/bin/timeout 5", "/usr/bin/timeout 5 printenv"),
        ] {
            assert!(covered(approved, approved), "{approved}");
            assert!(!covered(approved, asked), "{approved} must not cover {asked}");
        }
    }
}
