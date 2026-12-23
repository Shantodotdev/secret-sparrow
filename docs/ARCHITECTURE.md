# Architecture

Secret Sparrow is three programs around one encrypted file. Only one of them ever holds a key.

```text
 ssp (CLI) ─────────┐                          ┌── vault.ssv        encrypted vault
                    │  Unix socket, mode 0600  │   vault.ssv.1 to 5 earlier versions
 desktop app ───────┼────────── sspd ──────────┼── device.json      last version seen, PIN and
  Rust process      │      keys in guarded     │                    security key records
  web view (React)  │      memory              │   activity.log     encrypted activity
                    │                          └── system keyring   device secret key
```

## Parts

| Folder              | What it is                                                                                                                           |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `crates/ssp-core`   | Vault format, cryptography, item model, generator, one-time codes, imports, exports, recovery kit. Files only: no network, no async. |
| `crates/ssp-proto`  | Socket messages, their rights levels, framing and the client. Also the source of the front end's TypeScript types.                   |
| `crates/sspd`       | The agent: unlock, locks, sessions, approvals, rules, activity, backups.                                                             |
| `crates/ssp`        | The CLI: project identity, running commands, output masking, env file import, the Claude Code hook.                                  |
| `desktop/src-tauri` | The app's own process: keeps the session token, copies values, tray, windows. A thin layer over `ssp-proto`.                         |
| `desktop/isolation` | The isolation page that checks every message from the web view.                                                                      |
| `web`               | The React front end. It has a mock of the agent for work without one.                                                                |
| `packaging/linux`   | The systemd user unit and the udev rule for security keys.                                                                           |

## Keys

```text
master password ─┐
                 ├─ Argon2id ─> wrapping key ─ opens ─> vault key ─┬─ opens ─> env key
secret key ──────┘                                                 ├─ opens ─> personal key
                                                                   └─ HMAC ──> file, fingerprint,
                                                                               device, activity keys
```

- The vault key exists only during an unlock or a password change. After that the agent holds the env half and the personal half separately, and drops the personal half on its own timer.
- Each item is sealed with XChaCha20-Poly1305 and bound to its vault, half and slot. An HMAC covers the whole file. The exact layout is in [`format.rs`](../crates/ssp-core/src/format.rs).
- A PIN or security key opens a second copy of the vault key that lives only in the agent's memory, so a restart always needs the master password.

## A request

1. The client connects. The agent checks that it runs as the same user.
2. The client says `Hello`. While it can still be inspected, the agent reads its program, folder and parent process from `/proc`.
3. Every request has a rights level in [`calls.rs`](../crates/ssp-proto/src/calls.rs): **plain** for any program of the user, **opening** for requests that carry a password or PIN, **session** for the rest. The agent checks it in one place before anything else.
4. A session is a random token that only works on the connection that unlocked, and dies with a full lock.

## `ssp run`

1. `ssp` finds the project (`.ssp.toml`, or the `origin` remote), resolves the program to an absolute path and asks for the stage's keys.
2. The agent only accepts this from the `ssp` binary beside it. It works out the repository from the caller's folder and looks for a saved rule that matches the project, stage, command, repository, keys and masking.
3. Without a rule, the request waits as an approval. The app shows it, and the user decides.
4. The values are read from the vault only when they are handed out. `ssp` puts them in the child's environment and replaces them in its output, in plain, base64, hex, URL and JSON forms.

## The app

- The web view can only call the commands in one list, which the capability file, the isolation page, the Rust handler and the TypeScript types share. A test keeps them equal.
- The session token stays in the app's Rust process. Copying never sends a value to the web view. Revealing sends one value, which lives in one component until it hides again.
- The screens never ask on a timer. The agent's status has a revision number, and a change of it makes the visible lists load again. Such reads do not count as use, so an open window does not keep the vault open.

## Tests

- `ssp-core` has published vectors for its primitives, a saved version 1 vault that must always open, and tests that change, cut and swap parts of a file. `make fuzz` runs the parser on random input.
- `sspd` is tested over its real socket, including every session request without a token, with another connection's token, and a program that tries to approve itself.
- `ssp` runs real child processes, in pipes and pseudo-terminals.
