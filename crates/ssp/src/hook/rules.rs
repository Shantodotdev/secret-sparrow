//! Which commands and reads are refused. Unsure means allowed.

use super::words::{self, Command};
use std::{env, sync::LazyLock};

const MAX_DEPTH: usize = 4;

const ENVIRONMENT: &str = "it prints the environment";
const PROCESS: &str = "it reads the environment of a process";
const VAULT: &str = "it reads Secret Sparrow's vault";
const NO_COMMAND: &str = "`ssp` has no command that shows a value";
const NO_MASK: &str = "`ssp run --no-mask` shows the values in the output";

/// Programs that show what a file holds.
const READERS: [&str; 33] = [
    "cat", "tac", "less", "more", "head", "tail", "strings", "xxd", "od", "hexdump", "grep",
    "egrep", "fgrep", "rg", "awk", "sed", "tr", "cp", "dd", "base64", "sort", "uniq", "nl", "bat",
    "vim", "vi", "nano", "cut", "tee", "xargs", "diff", "scp", "rsync",
];

/// Why a shell command is refused.
pub fn check_command(script: &str) -> Option<&'static str> {
    script_reason(script, 0)
}

/// Why reading a file is refused.
pub fn check_read(path: &str) -> Option<&'static str> {
    if is_process_environment(path) {
        return Some(PROCESS);
    }

    is_vault(path).then_some(VAULT)
}

fn script_reason(script: &str, depth: usize) -> Option<&'static str> {
    if depth > MAX_DEPTH {
        return None;
    }

    words::split(script)?.iter().find_map(|command| command_reason(command, depth))
}

fn command_reason(command: &Command, depth: usize) -> Option<&'static str> {
    if command.redirects.iter().any(|path| is_vault(path)) {
        return Some(VAULT);
    }
    if command.redirects.iter().any(|path| is_process_environment(path)) {
        return Some(PROCESS);
    }

    words_reason(&command.words, depth)
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let name = name.strip_suffix('+').unwrap_or(name);
        !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    })
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Drops keywords, assignments and wrappers such as `sudo` in front of the program.
fn strip(mut words: &[String]) -> &[String] {
    loop {
        let Some((first, rest)) = words.split_first() else { return words };
        let keyword = ["{", "}", "!", "then", "do", "else", "if", "while", "until", "elif"];
        if keyword.contains(&first.as_str()) || is_assignment(first) {
            words = rest;
            continue;
        }

        let name = base_name(first);
        let takes_value: &[&str] = match name {
            "sudo" => &["-u", "-g", "-h", "-p", "-C", "-T", "-r", "-t"],
            "nice" => &["-n"],
            "timeout" => &["-s", "-k"],
            "exec" => &["-a"],
            "command" | "builtin" | "nohup" | "time" | "setsid" | "stdbuf" => &[],
            _ => return words,
        };
        let mut rest = rest;
        while let Some((option, after)) = rest.split_first().filter(|(w, _)| w.starts_with('-')) {
            // `command -v name` only looks a program up.
            if name == "command" && (option == "-v" || option == "-V") {
                return &[];
            }
            rest = after;
            if takes_value.contains(&option.as_str()) {
                rest = rest.get(1..).unwrap_or_default();
            }
        }
        // `timeout` has its duration before the program.
        if name == "timeout" {
            rest = rest.get(1..).unwrap_or_default();
        }
        words = rest;
    }
}

fn words_reason(words: &[String], depth: usize) -> Option<&'static str> {
    // Also bounds `env env env ...`, which would otherwise overflow the stack.
    if depth > MAX_DEPTH {
        return None;
    }
    let (first, args) = strip(words).split_first()?;
    let program = base_name(first);
    let helps = args.iter().any(|arg| arg == "--help" || arg == "--version");

    reads_secrets(program, first, args).or_else(|| match program {
        "printenv" => (!helps).then_some(ENVIRONMENT),
        "env" if !helps => env_reason(args, depth),
        "export" => (args.is_empty() || has_flag(args, 'p')).then_some(ENVIRONMENT),
        "declare" | "typeset" => declare_reason(args),
        "set" => args.is_empty().then_some(ENVIRONMENT),
        "ssp" => ssp_reason(args, depth),
        "sh" | "bash" | "zsh" | "dash" => {
            let option = args.iter().position(|arg| {
                arg.starts_with('-') && !arg.starts_with("--") && arg.contains('c')
            })?;
            script_reason(args.get(option + 1)?, depth + 1)
        }
        "eval" => script_reason(&args.join(" "), depth + 1),
        _ => None,
    })
}

fn has_flag(args: &[String], flag: char) -> bool {
    args.iter().any(|arg| arg.starts_with('-') && !arg.starts_with("--") && arg.contains(flag))
}

fn declare_reason(args: &[String]) -> Option<&'static str> {
    // `-f` and `-F` are about functions.
    if has_flag(args, 'f') || has_flag(args, 'F') {
        return None;
    }
    let names = args.iter().any(|arg| !arg.starts_with(['-', '+']));
    let lists = !names && (args.is_empty() || has_flag(args, 'x'));

    (has_flag(args, 'p') || lists).then_some(ENVIRONMENT)
}

/// `env` prints the environment unless a program follows its options and assignments.
fn env_reason(args: &[String], depth: usize) -> Option<&'static str> {
    let mut rest = args;
    let mut cleared = false;
    while let Some((word, after)) = rest.split_first() {
        match word.as_str() {
            "-u" | "--unset" | "-C" | "--chdir" => rest = after.get(1..).unwrap_or_default(),
            // The program is inside one string, which is not looked into.
            "-S" | "--split-string" => return None,
            "-i" | "-" | "--ignore-environment" => {
                cleared = true;
                rest = after;
            }
            _ if word.starts_with('-') || is_assignment(word) => rest = after,
            _ => return words_reason(rest, depth + 1),
        }
    }

    // An emptied environment has nothing of ours in it.
    (!cleared).then_some(ENVIRONMENT)
}

fn ssp_reason(args: &[String], depth: usize) -> Option<&'static str> {
    let at = args.iter().position(|arg| !arg.starts_with('-'))?;
    let rest = args.get(at + 1..).unwrap_or_default();
    match args.get(at)?.as_str() {
        "get" | "reveal" | "export" | "show" => Some(NO_COMMAND),
        "run" => {
            let split = rest.iter().position(|arg| arg == "--")?;
            let (options, program) = rest.split_at(split);
            if options.iter().any(|arg| arg == "--no-mask") {
                return Some(NO_MASK);
            }
            words_reason(program.get(1..)?, depth + 1)
        }
        _ => None,
    }
}

fn reads_secrets(program: &str, first: &str, args: &[String]) -> Option<&'static str> {
    // These print their arguments, so a path in them is only text.
    if matches!(program, "echo" | "printf") {
        return None;
    }

    let git_grep = program == "git" && args.first().is_some_and(|arg| arg == "grep");
    let searches = git_grep || matches!(program, "grep" | "egrep" | "fgrep" | "rg");
    let args = if git_grep { args.get(1..).unwrap_or_default() } else { args };
    let mut pattern_seen = false;
    let mut skip = false;
    let mut paths = vec![first];
    for arg in args {
        if std::mem::take(&mut skip) {
            continue;
        }
        if matches!(arg.as_str(), "-m" | "--message" | "--grep") {
            skip = true;
        } else if searches && matches!(arg.as_str(), "-e" | "--regexp") {
            skip = true;
            pattern_seen = true;
        } else if searches && !pattern_seen && !arg.starts_with('-') {
            pattern_seen = true;
        } else {
            paths.push(arg);
        }
    }

    if paths.iter().any(|path| is_vault(path)) {
        return Some(VAULT);
    }
    let reads = READERS.contains(&program);

    (reads && paths.iter().any(|path| is_process_environment(path))).then_some(PROCESS)
}

fn is_process_environment(word: &str) -> bool {
    !word.contains(char::is_whitespace) && word.contains("/proc/") && word.ends_with("/environ")
}

/// Whether a word is a path to the vault file or into its folder.
fn is_vault(word: &str) -> bool {
    if word.contains(char::is_whitespace) {
        return false;
    }
    if base_name(word) == "vault.ssv" {
        return true;
    }

    // Read once: a long command has many words.
    static CUSTOM: LazyLock<Option<String>> = LazyLock::new(|| {
        let data = env::var("XDG_DATA_HOME").ok().filter(|data| data.starts_with('/'))?;
        Some(format!("{data}/secret-sparrow"))
    });
    let folders = [
        ".local/share/secret-sparrow",
        "$XDG_DATA_HOME/secret-sparrow",
        "${XDG_DATA_HOME}/secret-sparrow",
    ];

    folders.into_iter().chain(CUSTOM.as_deref()).any(|folder| {
        word.match_indices(folder).any(|(at, _)| {
            let after = word[at + folder.len()..].chars().next();
            after.is_none_or(|c| c == '/' || c == '*')
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_that_show_values_are_refused() {
        for command in [
            "printenv",
            "printenv DATABASE_URL",
            "cd app && printenv | sort",
            "echo ok; env",
            "env | grep KEY",
            "/usr/bin/env",
            "env -0",
            "FOO=1 env",
            "env FOO=1 printenv",
            "sudo -u demo env",
            "export -p",
            "export",
            "declare -x",
            "declare -p",
            "typeset -xp",
            "set",
            "set | grep TOKEN",
            "cat /proc/self/environ",
            "tr '\\0' '\\n' < /proc/1234/environ",
            "strings /proc/$$/environ",
            "xxd /proc/*/environ | head",
            "dd if=/proc/self/environ",
            "grep KEY /proc/self/environ",
            "ssp get DATABASE_URL",
            "ssp reveal X",
            "/usr/local/bin/ssp export",
            "ssp show",
            "ssp run -- printenv",
            "ssp run --stage dev -- env",
            "ssp run -- sh -c 'echo; env'",
            "ssp run --no-mask -- bun dev",
            "cat ~/.local/share/secret-sparrow/vault.ssv",
            "ls $HOME/.local/share/secret-sparrow",
            "cp \"$XDG_DATA_HOME/secret-sparrow/vault.ssv\" /tmp/x",
            "base64 < ./vault.ssv",
            "echo \"$(printenv)\"",
            "echo `env`",
            "(printenv)",
            "bash -lc \"printenv\"",
            "true\nprintenv",
            "if true; then env; fi",
            "printenv>out.txt",
        ] {
            assert!(check_command(command).is_some(), "{command}");
        }
    }

    #[test]
    fn ordinary_commands_are_allowed() {
        for command in [
            "env FOO=1 cargo test",
            "env -u HOME bun dev",
            "env -i PATH=/bin sh build.sh",
            "env --version",
            "git commit -m 'block printenv and env'",
            "git commit -m \"$(cat <<'EOF'\nfeat: refuse printenv\n\nenv\nEOF\n)\"",
            "git log --grep vault.ssv",
            "git grep -n vault.ssv",
            "grep -rn printenv src/",
            "rg '/proc/self/environ' crates/",
            "grep -e vault.ssv README.md",
            "set -e",
            "set -euo pipefail; make",
            "export FOO=1",
            "declare -x FOO=bar",
            "declare -f my_function",
            "docker run --env FOO=1 image",
            "cat .env.example",
            "cat /proc/cpuinfo",
            "echo cat /proc/self/environ",
            "echo ~/.local/share/secret-sparrow",
            "ls ~/code/secret-sparrow/docs",
            "cat ~/.local/share/secret-sparrow-notes/a",
            "cat crates/ssp-core/tests/vectors/vault-v1.ssv",
            "command -v printenv",
            "which env",
            "ssp ls --stage dev",
            "ssp run -- bun dev",
            "ssp run -- env NODE_ENV=test bun test",
            "ssp run -- some-tool --no-mask",
            "ssp diff dev prod",
            "case $1 in env) echo;; esac",
            "echo 'unfinished; printenv",
            "# printenv",
            "cat <<< printenv",
            "echo $((1 + 2))",
            "",
        ] {
            assert_eq!(check_command(command), None, "{command}");
        }
    }

    #[test]
    fn a_very_long_chain_of_wrappers_does_not_overflow() {
        check_command(&"env ".repeat(50_000));
        check_command(&"env x ".repeat(30_000));
        check_command(&format!("{}printenv", "env ".repeat(50_000)));
        check_command(&"ssp run -- ".repeat(30_000));
    }

    #[test]
    fn reads_of_the_vault_and_process_environments_are_refused() {
        assert!(check_read("/home/demo/.local/share/secret-sparrow/vault.ssv").is_some());
        assert!(check_read("/home/demo/.local/share/secret-sparrow/device.json").is_some());
        assert!(check_read("/proc/self/environ").is_some());
        assert!(check_read("/home/demo/app/.env.example").is_none());
        assert!(check_read("/home/demo/secret-sparrow/README.md").is_none());
    }
}
