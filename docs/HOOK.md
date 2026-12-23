# The Claude Code guard hook

`ssp install-hook` adds a `PreToolUse` hook to Claude Code's user settings. Before each `Bash` or `Read` tool call, the hook refuses commands that would most likely put secret values into the transcript, and points to `ssp ls` and `ssp diff` instead.

**It catches mistakes. It is not a security boundary.** A program that was given a value can still print, store or send it.

## Install and remove

```sh
ssp install-hook            # add it
ssp install-hook --status   # is it there?
ssp install-hook --remove   # take it out
```

`--status` says it is installed only when the program that the hook runs exists and belongs to you or to root.

An AppImage is mounted at a path that changes and is gone after it quits. There `install-hook` first copies `ssp` to `~/.local/share/secret-sparrow/bin/ssp` and the hook runs that copy. After an update, run `ssp install-hook` again to refresh it.

The settings file is `$CLAUDE_CONFIG_DIR/settings.json`, or `~/.claude/settings.json`. When it is a symlink, its target is written. Before the first change, a copy is kept next to it as `settings.json.ssp-backup`. A file that is not valid JSON is left alone. Other settings keep their values and order; spacing inside the file may change.

## What it refuses

| Command                                                  | Why                                  |
| -------------------------------------------------------- | ------------------------------------ |
| `printenv`, `env` without a program                      | prints the environment               |
| `export`, `export -p`, `declare -x`, `declare -p`, `set` | prints the shell's variables         |
| `ps eww`, `ps auxe` (the `e` without a dash)             | prints the environment of processes  |
| `cat`, `strings`, `xxd`, `grep` ... on `/proc/*/environ` | reads another process's environment  |
| anything that names a path in the vault folder           | reads the vault                      |
| `cat`, `cp`, `grep` ... on a file named `vault.ssv`      | reads the vault                      |
| `ssp get`, `reveal`, `export`, `show`                    | no such command exists               |
| `ssp run --no-mask`                                      | prints values unmasked               |
| `ssp run -- printenv`, `ssp run -- env`                  | prints the values that were injected |

The same applies inside `$(...)`, backticks, subshells, `sh -c "..."` and `eval`, and behind `sudo`, `timeout`, `nohup` and similar wrappers. The `Read` tool is refused for the vault and for `/proc/*/environ`.

Commands such as `env FOO=1 cargo test`, `set -e`, `ps -ef`, `docker run --env`, `find . -name vault.ssv`, searching source code for the word `printenv` or `vault.ssv`, or reading `.env.example` are allowed. The copy of `ssp` in the vault folder may be named.

## Limits

The hook reads the command text only. It does not run or expand anything, and when it is unsure it allows the command. In particular it does not see:

- what a script, a `make` target or a package script runs;
- code given to another interpreter, such as `python -c "print(os.environ)"`;
- aliases, functions, variables and globs that stand for a command or a path (`p=printenv; $p`);
- a path reached by changing folder first, such as `cd ~/.local/share && cat secret-sparrow/*`;
- here-documents fed to a shell, `env -S`, `find -exec`, and other indirect ways;
- other tools than `Bash` and `Read`, such as search tools.

When the hook itself fails (input it does not understand, more than 1 MiB, an internal error), it exits with 0 and the tool call goes ahead.
