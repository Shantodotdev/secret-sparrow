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
const RUNS_ANYTHING: [&str; 31] = [
    "sh", "bash", "zsh", "fish", "dash", "ksh", "csh", "tcsh", "busybox", "env", "sudo", "doas",
    "su", "nohup", "setsid", "timeout", "time", "nice", "ionice", "stdbuf", "xargs", "watch",
    "script", "strace", "ltrace", "gdb", "eval", "ssh", "find", "parallel", "awk",
];

/// First arguments that only mean something together with the next one, as in `bun run dev`.
const TAKES_A_NAME: [&str; 8] = ["run", "exec", "x", "dlx", "compose", "tool", "task", "script"];

impl CommandScope {
    /// The widest scope a saved rule may give this command.
    ///
    /// Normally that is the program and its first argument, such as `bun dev`. With `run` and
    /// similar words it takes in the script's name too. A shell, a wrapper such as `env`, a
    /// command without arguments, and one whose first arguments are options (`node -e …`) are
    /// covered exactly as they are and nothing else.
    pub fn of(argv: &[String]) -> Self {
        let exact = || Self::Exactly(argv.to_vec());
        let program = argv.first().map_or("", |path| path.rsplit('/').next().unwrap_or(path));
        let plain = |index: usize| {
            argv.get(index).filter(|word| !word.is_empty() && !word.starts_with('-'))
        };

        let Some(first) = plain(1) else { return exact() };
        if RUNS_ANYTHING.contains(&program) {
            return exact();
        }
        let words = if TAKES_A_NAME.contains(&first.as_str()) {
            if plain(2).is_none() {
                return exact();
            }
            3
        } else {
            2
        };

        Self::StartsWith(argv.iter().take(words).cloned().collect())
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
