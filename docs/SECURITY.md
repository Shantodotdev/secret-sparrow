# Security model

## What it protects against

- A stolen laptop while the vault is locked, and a stolen or leaked vault or backup file.
- Env files with real values left in worktrees.
- Coding agents that print, paste or log a secret by accident.
- A program of the same user that asks `sspd` for more than the CLI is allowed.

## What it does not protect against

- Malware running as your user while the vault is unlocked. It can read other programs' memory, screen and keyboard in ways no vault can stop.
- A program you approved that sends its secrets elsewhere. Approving `bun dev` approves whatever that script does later.
- Losing both the master password and the recovery kit. The data is gone by design.

State these limits plainly in the app and the docs. Never claim more than the code does.

## Rules

1. **Keys.** Master password and device secret key go through Argon2id (at least 64 MiB, 3 passes, 4 lanes; tuned toward one second) to unwrap a random vault key. `personal` and `env` have separate keys. Keys live in locked memory and are wiped on lock.
2. **Encryption.** Each item is sealed with XChaCha20-Poly1305 and a fresh random nonce, with the vault id, item id and format version bound in. The header is authenticated. Any mismatch is an error, never a partial result.
3. **Processes.** `sspd`, `ssp` and the app switch off core dumps and debugger attach in release builds, before they touch a secret.
4. **Socket.** Mode 0600 in `$XDG_RUNTIME_DIR`, same user only, bounded message size, timeouts, and a limit on failed unlocks.
5. **Rights.** A plain connection can list masked entries, compare fingerprints, ask for an approved run, lock, and read the status. Everything else needs a token from an unlock on that connection.
6. **Quick unlock.** A PIN or security key works only within its time window and never after a reboot. Three wrong PINs require the master password.
7. **Approvals.** Shown only in the app, focus on Deny, with the full command and folder. Text that comes from the caller is shown escaped and never shortened without saying so. `prod` is approved every time.
8. **Fingerprints.** HMAC-SHA256 with a key derived from the vault key, 8 hex characters, none for values under 12 characters.
9. **Web view.** Strict CSP, no remote content, no inline script, isolation pattern, only the commands the screens use, dev tools off in release builds.
10. **Clipboard.** Marked as sensitive where the desktop supports it, and cleared after 30 seconds if it still holds the copied value.
11. **Files.** Vault, backups and temporary files are created with mode 0600, written atomically, and never follow a symlink someone else placed.
12. **Supply chain.** Exact versions, committed lock files, `cargo deny`, GitHub Actions pinned to a commit, and read-only CI permissions.
