# Secret Sparrow: local password manager and agent secret broker

Secret Sparrow is a local, encrypted vault written in Rust with a Tauri desktop app. It holds two kinds of secrets: personal passwords that only you can see, and env values for projects. Agents and worktrees receive env values as process environment without the values being shown to them.

The first release covers the env broker, the desktop app, personal passwords and local backups. Google Drive backup and browser autofill come later.

## How the work runs

- Waves run in order, except that work with no shared files runs in parallel. Each wave ends with something you can use daily.
- No home-made crypto. Only audited primitives: Argon2id, XChaCha20-Poly1305, HMAC-SHA256, from RustCrypto or the `age` crate.
- The CLI and every agent can only reach the `env/*` namespace, and only through `ssp run`. Seeing a value, or touching `personal/*`, happens in the Tauri app after you approve it.
- Every crypto and format change gets unit tests, a fuzz target and a round-trip test against a saved older vault.
- `cargo fmt`, `cargo clippy -D warnings` and Prettier (for the front end) run before each change lands.

## Rollout

| Wave | Focus                                        | Items                                                                                                                                                                       |
| ---- | -------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A    | Core library                                 | 1 Crate layout, 2 Vault format and crypto, 3 Namespaces and item model                                                                                                      |
| B    | Unlock and background agent                  | 4 Background agent sspd, 5 Unlock methods, 6 Auto-lock rules                                                                                                                |
| C    | Env broker for worktrees and agents          | 7 Project identity, 8 ssp run, 9 Fingerprints and masked listing, 10 Agent policy and approvals, 11 Output masking, 12 Claude Code guard hook, 13 Import existing env files |
| D    | Desktop app                                  | 28 Design system and app shell, 14 Tauri shell and hardening, 15 Env secrets screens, 16 Approval dialog                                                                    |
| E    | Local backup and recovery                    | 18 Rollback guard and local backups, 19 Recovery kit and restore drill                                                                                                      |
| F    | Personal passwords                           | 20 Personal items, 21 Password generator, 22 Import from 1Password, 23 Export to a standard format                                                                          |
| G    | Hardening and review                         | 29 Security and performance and UI review                                                                                                                                   |
| H    | Postponed: Drive backup and browser autofill | 17 Google Drive backup, 24 Native messaging host, 25 Browser extension, 26 Autofill matching and phishing guard, 27 Save and update logins from the browser                 |

Waves A to C replace `.env` files in every worktree. Wave H is out of scope for the first release: leave room for it in the format, but write no code for it.

## 1. Crate layout

### Why

The CLI, the background agent, the Tauri app and the browser host must share one implementation of the format and crypto, so a fix lands everywhere at once.

### Steps

- One Cargo workspace: `crates/ssp-core` (format, crypto, items; no I/O beyond files), `crates/ssp-proto` (socket messages), `crates/sspd` (background agent), `crates/ssp` (CLI) and `desktop/src-tauri` (Tauri app). The front end is in `web/`.
- `ssp-core` has no network or UI dependencies. Use `secrecy` and `zeroize` for every secret type.
- Keep all RustCrypto crates on the same 2026 trait line (`aead` 0.6, `digest` 0.11, `hmac` 0.13, `sha2` 0.11, `argon2` 0.6, `chacha20poly1305` 0.11). Mixing major lines breaks the shared traits.
- CI: fmt, clippy, tests, `cargo deny` for licenses and advisories (it catches unmaintained crates such as the old zbus 5 subcrates).

### Done when

- `cargo test --workspace` passes in CI, and `ssp-core` builds without Tauri or networking crates.

## 2. Vault format and crypto

### Why

Everything else rests on this. It must be simple, versioned and built only from standard primitives.

### What we found

- Argon2id is the current recommendation (OWASP, RFC 9106). OWASP's floor of 19 MiB and 2 passes is meant for servers that check many logins. A local vault unlocks rarely, so go far higher: never below RFC 9106's second option (64 MiB, 3 passes, 4 lanes), and tune toward about one second on this machine (for example 256 MiB). Store the parameters in the header so they can be raised later.
- `argon2` 0.6 (RustCrypto, Aug 2026) and `chacha20poly1305` 0.11 (Jun 2026) are current and widely used. The chacha20poly1305 code had an NCC Group review with no significant findings, though that review was of an older version. `aws-lc-rs` is the audited, FIPS-certified alternative, but it adds a C build and we need XChaCha's random 24-byte nonces, so RustCrypto stays.
- Don't use the `age` crate for the vault itself: it is still marked beta before 1.0, and our format only needs Argon2id plus one AEAD.
- A 1Password-style device secret key, mixed with the master password, makes a stolen Drive copy useless without the device or the printed recovery kit.

### Steps

- Key hierarchy: master password + secret key go through Argon2id to make the key-encryption key, which unwraps a random vault key. Changing the password only rewraps the vault key.
- Each item encrypted on its own with XChaCha20-Poly1305 and a random nonce. The item id and vault id are bound in as associated data, so items cannot be swapped between slots or vaults.
- Header: format version, KDF parameters, vault id, monotonic version counter, wrapped vault key. The header is authenticated.
- Atomic writes: write a temp file, fsync, rename. Keep the last 5 local copies.
- Fuzz the parser with `cargo fuzz`. Keep known-answer test vectors in the repo.

### Done when

- A vault survives create, unlock, add, edit, change password and reopen, with tests for wrong password, tampered byte, swapped item and truncated file, each rejected with a clear error.

## 3. Namespaces and item model

### Why

Personal passwords and env values need different rules. The split must live in the data, not only in the UI.

### Steps

- Two namespaces with separately wrapped keys: `personal/*` and `env/<project>/<stage>/*` (stages such as `dev`, `staging`, `prod`).
- Env item: key name, value, project, stage, note, created and rotated dates.
- Personal item types are added in wave F. Reserve the type field now.
- The `personal` key is never loaded by any code path the CLI can reach.

### Done when

- A test proves that the CLI process cannot decrypt a personal item even with the vault unlocked.

## 4. Background agent sspd

### Why

Typing the master password for every command is too much. A background process holds the unlocked key, like ssh-agent.

### What we found

- `secrecy` 0.10 only zeroizes on drop; its own docs point to the `secrets` crate for `mlock` and `mprotect`.
- Making the process non-dumpable (`PR_SET_DUMPABLE` 0) also blocks same-user `ptrace` attach, which matters because agents run as your user.

### Steps

- `sspd` runs as a systemd user service and listens on a Unix socket in `$XDG_RUNTIME_DIR` with mode 0600.
- Check the caller with `SO_PEERCRED`: same user id only. Log the caller's pid and executable path for every request. `/proc/<pid>/exe` can't be read when the caller is non-dumpable, so decide how `ssp` identifies its parent process before hardening the CLI, and test it.
- Two rights levels on the socket. A plain connection can only do CLI requests. App requests (reveal, edit, approve, policy) need a session token that `sspd` hands out only after a full or quick unlock on that connection. Without this, any program of the same user could pose as the app and approve itself.
- Hold the unlocked keys in the `secrets` crate's guarded memory (libsodium: `mlock`, `mprotect` while unused, guard pages), and zeroize them on lock. If `secrets` turns out to be unmaintained when we start, use `region` 4 for `mlock` plus `zeroize`.
- Call `secmem_proc::harden_process()` first thing in `main` (release builds only): it switches core dumps off, makes the process non-dumpable so other processes of the same user can't attach a debugger or read `/proc/<pid>/mem`, and checks for an attached tracer.
- Drop `memsec` from the plan: no release in over two years.
- Small request protocol: `unlock`, `lock`, `status`, `run-env`, `list-masked`, `fingerprint`. `run-env` returns values only for an approved command, and only to `ssp run`. No other CLI request returns a plaintext value.

### Done when

- After unlocking once, `ssp run` works from any terminal and worktree without a prompt, and a process run as another user is refused.

## 5. Unlock methods

### Why

Strong security without typing the master password all day.

### What we found

- `keyring` 4 split into `keyring-core` plus one crate per store. The zbus-based Secret Service store still pulls zbus 5 subcrates that RustSec now flags as unmaintained (RUSTSEC-2026-0370, 0371, 0372). The libdbus store avoids them, at the cost of compiling libdbus (no system package needed).
- `ctap-hid-fido2` 3.6 is the mature pure-Rust FIDO2 client (CTAP 2.0 to 2.2, tested with YubiKey 5 and Bio). Version 3.5.12 fixed hmac-secret under PIN protocol 2, so require 3.6 or newer. Fallback: Yubico's `libfido2` through `fido2-rs`. Skip `ctap-fido2`: it only started in May 2026.

### Steps

- Full unlock: master password, once after boot or after a long lock.
- Quick unlock: a PIN, or a YubiKey through FIDO2 hmac-secret with `ctap-hid-fido2`. The material a PIN unlocks lives only in `sspd`'s guarded memory, so a reboot clears it. Three wrong PINs drop it and ask for the master password.
- The keyring is not a gate: any program of the same user can read it while it is open. Use it only to store the device secret key, never anything that unlocks the vault by itself. Where no keyring runs, use a file with mode 0600.
- Keyring access through `keyring-core` 1.x plus `dbus-secret-service-keyring-store` (GNOME Keyring or KWallet over libdbus). Wrap it behind a small trait of our own, so the next churn in the keyring crates touches one file.
- Ship a udev rule so the YubiKey's hidraw device is readable without root.
- Quick unlock works only within a window (for example 24 hours) after the last full unlock.
- Unlock prompts appear in the Tauri app. The CLI never reads the master password.

### Done when

- A normal day needs one master password entry and quick unlocks after that, and a reboot always asks for the full password.

## 6. Auto-lock rules

### Why

An unlocked vault on an unattended machine is the most likely real-world leak.

### Steps

- Lock everything on screen lock and suspend: listen for logind's `PrepareForSleep` (manager) and `Lock` (session) signals with `zbus` 6 and two small hand-written proxies. `logind-zbus` has had no release in over a year and sits on zbus 5.
- Idle timeouts per namespace: `env` after 8 hours, `personal` after 10 minutes. Both can be changed in settings.
- `ssp lock` and a tray menu item lock everything at once.

### Done when

- Locking the screen, suspending, or going idle each drops the right keys, checked by `ssp status`.

## 7. Project identity

### Why

Every worktree of a repo must find the same secrets, whatever folder it sits in.

### Steps

- Commit a `.ssp.toml` to each repo: project id plus the list of key names per stage. Values never appear in it.
- If there is no file, fall back to the normalized `origin` remote URL.
- `ssp check` lists keys the project needs that are missing in the vault, and keys in the vault that the project no longer lists.

### Done when

- Two worktrees of the same repo, in different folders, resolve to the same project and the same keys.

## 8. ssp run

### Why

This replaces `.env` files. Secrets go straight into the process environment.

### Steps

- `ssp run [--stage dev] -- <command>` gets the values from `sspd` and starts the command with them set.
- For tools that insist on a file (docker compose `env_file`, some framework loaders): `ssp run --file .env -- <command>` writes the file to `$XDG_RUNTIME_DIR` (memory only, mode 0600), points the tool at it, and deletes it when the command exits.
- Pass signals and exit codes through, so it works under dev servers and test runners.
- `ssp shell` opens a subshell with the env set, for longer sessions.

### Done when

- A project's dev server and tests run in a fresh worktree with no `.env` file on disk.

## 9. Fingerprints and masked listing

### Why

Agents sometimes need to compare values (is staging using the same key as dev?) without seeing them. Showing first and last characters leaks too much for short values.

### What we found

- An agent that can add a value and read its fingerprint can test guesses. That is harmless for random keys but not for short or guessable values, so show no fingerprint for values under 12 characters.

### Steps

- Fingerprint: HMAC-SHA256 of the value with a fingerprint key derived from the vault key, cut to 8 hex characters. Same value means same fingerprint. The fingerprint says nothing about the value itself.
- `ssp ls` shows key name, known public prefix only (such as `sk_live_` or `ghp_`), length and fingerprint. Never other characters.
- `ssp diff dev staging` shows which keys match by fingerprint.

### Done when

- An agent can answer "do dev and staging share this key?" using only `ssp ls` and `ssp diff`, and no command prints any secret characters beyond a known public prefix.

## 10. Agent policy and approvals

### Why

A program that receives a secret can print it. The broker must decide which commands get which secrets, and you must approve anything new.

### What we found

- The daemon cannot tell an agent from you at the keyboard by looking at the caller. So every CLI caller gets the same limited rights, and the approval dialog in the app is the real gate.
- An approved command can change what it does: approving `bun dev` also approves whatever `package.json` says tomorrow. Show this in the dialog's help text and in `docs/SECURITY.md`, and keep `prod` on approval every time.

### Steps

- Policy per project and stage: allowed commands (program plus first argument, such as `bun dev` or `cargo test`) and which keys each one gets.
- A new command, project or stage pops up the approval dialog (item 16) with choices: once, for 8 hours, always.
- `prod` stage needs approval every time by default.
- No `reveal`, `get` or `export` commands in the CLI.

### Done when

- `ssp run -- printenv` for an unapproved command is held until you approve it in the app, and rules you saved are applied on the next run without asking.

## 11. Output masking

### Why

It catches accidental leaks, such as a test that logs its config, before they reach an agent's context.

### Steps

- When the output is a terminal, run the child in a pseudo-terminal so colors, prompts and dev servers keep working. Match values that are split across two reads.
- `ssp run` pipes the child's stdout and stderr and replaces any secret value with `‹KEY_NAME›`.
- Also match the base64 and URL-encoded forms of each value.
- Don't mask very short values (under 6 characters) to avoid false hits, and warn about them in `ssp check`.
- `--no-mask` exists only for commands you approved in the dialog with that option.

### Done when

- A script that prints every env value shows only masked names in the terminal and in an agent's transcript.

## 12. Claude Code guard hook

### Why

A second line against mistakes, not a security boundary.

### Steps

- A PreToolUse hook on Bash that blocks `printenv`, `env` with no command, `cat /proc/*/environ`, `ssp` subcommands that don't exist for agents, and reading the vault file directly.
- Ship it as an install command, `ssp install-hook`, that adds it to the user settings.
- Document the limits plainly: a determined program can still leak what it was given.

### Done when

- The blocked commands are refused with a message pointing to `ssp ls` and `ssp diff` instead.

## 13. Import existing env files

### Why

Moving the current projects over should take minutes, and it should remove the plaintext files.

### Steps

- `ssp import .env --stage dev` reads the file, stores each value, and writes the key names into `.ssp.toml`.
- Find `.env*` files across worktrees, group them by project, and show conflicting values by fingerprint.
- Offer to securely delete the imported files once a `ssp run` succeeds.

### Done when

- Every current project runs through `ssp run` and no `.env` file with values is left in any worktree.

## 28. Design system and app shell

### Why

The app should feel like Super Sparrow: neat, modern and easy to use, with every feature one or two clicks away.

### Steps

- Follow `docs/DESIGN.md` and the reference screens in `docs/design/`.
- Build the shared parts first: sidebar, list rows, buttons, inputs, select, modal, drawer, toasts, context menu, command palette, skeletons, empty states.
- First-run onboarding: create a vault, set the master password, save the recovery kit, import.
- Locked screen, home, personal vault, env projects, approvals, activity, generator, security report and settings all use the same parts.

### Done when

- Every screen is checked by eye at the sizes listed in `docs/DESIGN.md`, with no clipped, overlapping or stretched content, and the whole app works from the keyboard.

## 14. Tauri shell and hardening

### Why

The app is where you see values, approve agents and manage personal passwords, so the web view must never become a way in.

### What we found

- Tauri 2 limits what the web view can call through capability files. The isolation pattern adds a check on every message from the front end, and Tauri recommends it whenever it can be used.
- Tauri's own guidance is never to handle secrets in the front end. Don't use `tauri-plugin-stronghold`: our vault already does that job, and two secret stores would double the attack surface.

### Steps

- Strict CSP, no remote content, no `eval`. Only the commands the UI needs are exposed through capabilities.
- The front end receives plaintext only after a "reveal" or "copy" click, and copying clears the clipboard after 30 seconds.
- The app talks to `sspd` over the same socket as the CLI, with a higher-rights session that needs a fresh unlock.
- Tray icon with lock state and "Lock now".

### Done when

- A review of the capability files shows no command the UI doesn't use, and the CSP blocks all remote loads.

## 15. Env secrets screens

### Why

Managing projects, stages and keys should be quicker than editing `.env` files.

### Steps

- Projects list, then stages, then keys with masked values, fingerprints and rotation dates.
- Add, edit, rotate, copy and compare across stages.
- Show which worktrees and commands used each key recently, from the `sspd` log.

### Done when

- Adding a new key to a project and using it in `ssp run` takes under a minute without the terminal.

## 16. Approval dialog

### Why

This is the gate between agents and secrets, so it must be clear and hard to click through by mistake.

### Steps

- Shows the project, stage, full command, working folder, the calling process and which keys it wants.
- Choices: deny, allow once, allow for 8 hours, always allow. `prod` offers only "allow once".
- Keyboard focus starts on "Deny". Approvals for `prod` need a quick unlock.
- A list of saved rules, each with a revoke button.

### Done when

- Every path that hands secrets to a new command goes through this dialog, and revoked rules take effect on the next run.

## 18. Rollback guard and local backups

### Why

An older copy restored from a backup, by accident or on purpose, could bring back revoked keys or hide recent changes.

### Steps

- Refuse to load a vault whose version counter is lower than the highest one this device has seen, unless you confirm a restore.
- Merging with a second device is postponed together with Drive backup. Keep per-item timestamps now so it can be added without a format change.
- "Back up now" in the app writes the encrypted vault to a folder you choose. Show the last backup time.

### Done when

- Restoring an older backup needs your explicit confirmation, and a test proves an older vault file is refused without it.

## 19. Recovery kit and restore drill

### Why

With no company behind it, forgetting the master password must not mean losing everything.

### Steps

- Emergency kit PDF: the secret key, a QR code of it, and blank space to write the master password. Print it, don't store it online.
- Restore on a clean machine from a backup file, in the app: pick the file, enter the secret key and the master password.
- A reminder every 6 months to run the restore drill on a spare user account or VM.

### Done when

- A full restore from a backup file onto a clean profile works using only the printed kit and the master password.

## 20. Personal items

### Why

This replaces 1Password for everyday logins.

### Steps

- Item types: login (URL list, username, password, TOTP), secure note, card, identity.
- TOTP codes with `totp-rs` 6 (new builder API; turn on its `zeroize` and `otpauth` features), shown with a countdown.
- Search, tags, favorites, password history per item.
- Personal items open only in the app, after the `personal` key is unlocked.

### Done when

- Day-to-day logins, notes and 2FA codes are usable from the app with no 1Password running.

## 21. Password generator

### Why

New and rotated passwords should be strong by default.

### Steps

- Random passwords (length and character sets) and word-based passphrases from a bundled word list.
- Strength estimate with `zxcvbn` 3.1 (maintained, released Nov 2026).
- A report of weak and reused passwords, checked by fingerprint inside the vault.

### Done when

- The generator is one click from any login form in the app, and the report lists every reused password.

## 22. Import from 1Password

### Why

Moving years of logins by hand is not realistic.

### What we found

- 1Password exports a `.1pux` file: a zip with an `export.data` JSON file and any attachments.

### Steps

- Parse `.1pux` (and CSV as a fallback), map item types, keep TOTP secrets, URLs and notes.
- Show a summary of what was imported and what was skipped, then shred the export file.

### Done when

- A full 1Password export imports with item counts matching, and spot checks of 20 items match the originals.

## 23. Export to a standard format

### Why

A bug in Secret Sparrow must never lock you out of your own data.

### What we found

- `keepass` 0.18 reads every KeePass format, but its KDBX4 writer is still labelled experimental.
- `age` 0.13 (Dec 2026) is the Rust library behind `rage` and reads files from the Go `age` tool, but is still marked beta before 1.0.

### Steps

- Write two exports every time: KDBX4 through `keepass` with the `save_kdbx4` feature, and passphrase-encrypted JSON through `age` with a documented schema.
- A round-trip test reopens both after writing and compares every item, so a writer bug fails the export instead of hiding.

### Done when

- An export opens in KeePassXC (or decrypts with the `age` CLI) with every item intact.

## 29. Security, performance and UI review

### Why

Secrets need a second look by someone who did not write the code.

### Steps

- Review each area against `docs/SECURITY.md`: key handling, socket rights, policy bypasses, Tauri capabilities and CSP, logs and error messages that could hold a value.
- Try to break it: a second local program posing as the app, a tampered vault, a hostile project file, secrets in crash output.
- Measure and record: unlock time, vault with 5,000 items, search, `ssp run` overhead, app start and idle memory.
- Walk every screen in the built app and fix what looks wrong.

### Done when

- No open blocking or should-fix finding, the numbers are written in `docs/PERFORMANCE.md`, and CI is green on `main`.

## 17. Google Drive backup

### Why

An off-machine copy so a lost or broken laptop doesn't mean lost passwords.

### What we found

- The `drive.appdata` scope gives the app a hidden folder that only it can see, and no access to your other files. Google lists it as non-sensitive, so the OAuth app needs no security review.
- That folder is deleted if you remove the app from your Drive, and you can delete it by hand. So Drive is one of two backups, never the only one: the 5 local copies (item 2) and the printed kit (item 19) stay.
- `google-drive3` plus `yup-oauth2` would work but bring a large generated API and hyper stack for three calls. The `oauth2` crate (desktop flow with PKCE and a loopback redirect) plus `reqwest` for `files.list`, `files.create` and `files.update` is much smaller.

### Steps

- Upload the already-encrypted vault file after each change, debounced to at most once a minute.
- OAuth with the `drive.appdata` scope only, using `oauth2` with PKCE. Keep the refresh token in the system keyring.
- Keep the last 30 versions in Drive.
- Show the last successful backup time in the app and warn after 7 days without one.

### Done when

- A fresh install can sign in to Drive and list the backups, and the file in Drive is the same encrypted blob as on disk.

## 24. Native messaging host

### Why

Browsers can't open Unix sockets. Native messaging is the standard bridge between an extension and a local program.

### What we found

- Chrome and Firefox start a native host program and talk to it as JSON over stdin and stdout. The host manifest lists which extension ids may connect: `~/.config/google-chrome/NativeMessagingHosts/` for Chrome, `~/.mozilla/native-messaging-hosts/` for Firefox.

### Steps

- `ssp-native-host` relays requests to `sspd` and allows only Secret Sparrow's own extension ids.
- Requests limited to: list matches for an origin, fill one item, save a new login. No bulk listing.
- Write the 4-byte length plus JSON framing ourselves (about 50 lines, strict size limits). It is security-critical and the `native_messaging` crate is young (0.3). Use that crate's manifest paths as a reference for `ssp install-browser`, which writes the host manifests.

### Done when

- The extension can ask for matches for the current site and gets only items for that site.

## 25. Browser extension

### Why

Autofill is the daily feature that makes a password manager worth using.

### Steps

- One Manifest V3 extension for Chrome and Firefox.
- Toolbar popup with search and the current site's logins. Inline icon in username and password fields.
- The extension never stores secrets. Values go straight from the host into the form field.
- Keyboard shortcut to fill the best match.

### Done when

- Logging in to everyday sites takes one click or one shortcut in both browsers.

## 26. Autofill matching and phishing guard

### Why

Filling a password on a lookalike site is the main way autofill goes wrong.

### Steps

- Match by registrable domain using the public suffix list, so `login.example.com` matches `example.com` but `example.com.evil.io` does not. Use the `psl` crate: it compiles the list into code and republishes daily, so keep it current with Dependabot. Include the private section, so `alice.github.io` and `bob.github.io` never share logins.
- Fill only after a click or shortcut, never on page load. Fill only into the top frame, or a same-site frame.
- Refuse to fill on `http` pages and warn on punycode lookalikes.
- Filling needs the `personal` namespace unlocked, which reuses the quick unlock.

### Done when

- Tests with lookalike domains, iframes from other sites and plain `http` pages all refuse to fill.

## 27. Save and update logins from the browser

### Why

New accounts and password changes should reach the vault without opening the app.

### Steps

- Detect a submitted login or sign-up form and offer to save or update the item.
- Offer the generator in new-password fields.
- Changes go through `sspd`, so they trigger the Drive backup.

### Done when

- Signing up on a new site and changing a password on an existing one both end up in the vault with one click.

## Threat model

- **Protected:** a stolen laptop while locked, a stolen or leaked backup file, `.env` files left in worktrees, agents pasting secrets into chat or logs by accident, another program of the same user trying to approve itself.
- **Not protected:** malware running as your user while the vault is unlocked, and any program you approved deliberately sending a secret elsewhere. Masking and the hook reduce accidents, they don't stop a determined program.
- **Single points of failure:** the master password and the printed recovery kit. Lose both and the data is gone by design.

## Libraries

Checked online in December 2026.

| Need                             | Crate                                                  | Verdict                                                                                      |
| -------------------------------- | ------------------------------------------------------ | -------------------------------------------------------------------------------------------- |
| Password key                     | `argon2` 0.6                                           | Keep. RustCrypto, Aug 2026                                                                   |
| Encryption                       | `chacha20poly1305` 0.11 (XChaCha20-Poly1305)           | Keep. Reviewed by NCC Group (older version). `aws-lc-rs` is the audited C-backed alternative |
| Fingerprints                     | `hmac` 0.13 + `sha2` 0.11                              | Keep. Same RustCrypto trait line                                                             |
| Wiping secrets                   | `zeroize` 1.9, `secrecy` 0.10                          | Keep. `secrecy` has no `mlock`                                                               |
| Locked key memory                | `secrets` (libsodium)                                  | New. Replaces `memsec` (no release in 2+ years). Fallback `region` 4                         |
| Process hardening                | `secmem-proc` 0.3                                      | New. Core dumps and `ptrace` off                                                             |
| System keyring (device key only) | `keyring-core` 1 + `dbus-secret-service-keyring-store` | Changed. `keyring` 4 split into parts; avoids flagged zbus 5 subcrates                       |
| YubiKey                          | `ctap-hid-fido2` 3.6                                   | New. hmac-secret with PIN protocol 2. Fallback `fido2-rs` (libfido2)                         |
| Screen lock and suspend          | `zbus` 6                                               | New. Small hand-written logind proxies                                                       |
| Drive backup                     | `oauth2` + `reqwest`                                   | New. Lighter than `google-drive3` + `yup-oauth2`                                             |
| TOTP                             | `totp-rs` 6                                            | Keep. New builder API                                                                        |
| Password strength                | `zxcvbn` 3.1                                           | Keep                                                                                         |
| Export                           | `keepass` 0.18 (`save_kdbx4`) + `age` 0.13             | Keep both. Writer is experimental and `age` is pre-1.0, so round-trip test every export      |
| Domain matching                  | `psl` 2                                                | Changed from `publicsuffix`. Compiled list, updated daily                                    |
| Browser bridge                   | own framing                                            | `native_messaging` 0.3 only as a reference                                                   |
| Desktop app                      | Tauri 2                                                | Keep. Capabilities, isolation pattern, strict CSP, no Stronghold plugin                      |
| Async runtime                    | `tokio`                                                | Keep                                                                                         |

## Later

- Google Drive backup and browser autofill (wave H).
- Passkeys stored in the vault and offered through the extension.
- Mobile app (Tauri 2 mobile) with read-only access first.
- Sharing a single item or project with a teammate.
