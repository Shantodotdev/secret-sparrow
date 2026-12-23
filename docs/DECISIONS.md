# Decisions

Notable choices made while building the first release, newest section last. The plan says what is built; this file says why it is built this way where the plan left room.

## Vault format

- **The device secret key is Argon2's own secret input.** It is 128 random bits with a 32-bit check, printed as `SSP1-` and eight groups of four characters. 128 bits cannot be guessed, and the key stays short enough to type from paper.
- **The whole file is authenticated, not only the header.** Each item is sealed for its own slot, and an HMAC over the complete file stops removing an item or putting back an older version of one. A plain checksum in front of it tells damage from tampering.
- **Item text is padded to 64 bytes**, so the file does not show exact value lengths.
- **Keys use `secrets` 1.3** (libsodium guarded memory). It had a release in April 2026, so the `region` fallback is not needed. Decrypted values live in ordinary memory that is wiped when dropped; only keys are locked in memory.
- **Purpose-bound keys come from HMAC-SHA256** with a label, which needs no crate beyond the plan's list.
- **Approval rules and settings are items in the `env` half**, so they get the same protection and rollback guard as values. A restore from a backup drops the rules, because they name folders and programs of the old device and one may have been revoked since.

## Agent and rights

- **A session token is only good on the connection that unlocked.** Knowing the token of another connection gives nothing.
- **Rules are tied to a repository or folder.** Without that, any other repository could name the same project id in its `.ssp.toml` and use its saved rules. Worktrees count as their main repository, so they never ask again.
- **"Always allow" covers the program and its first argument**, and with `run`, `exec` and similar words also the script's name. An interpreter that is run that way (`uv run python app.py`) also counts its script. Shells, wrappers such as `env` or `flock`, commands in a container, commands without arguments and ones that start with an option are only covered exactly as they are.
- **A rule lists its keys.** When a command later wants another key, it asks again.
- **Importing from the CLI needs an approval.** The plan lets `ssp import` store values, and the security rules let a plain connection only ask. So the CLI offers the values and the app shows what would change.
- **Key names that change what runs are refused** (`LD_*`, `PATH`, `BASH_ENV` and a few more), in the app, the CLI and imports.
- **Password strength and the generator need no session.** They touch no vault data, and the first run needs them before a vault exists.
- **PIN and security key material is stored sealed by the vault itself**, so a PIN survives a restart but only works after the next full unlock.

- **Reading lists does not count as use.** The app loads visible lists again whenever something changes, for example each time an agent runs a command. If that counted, personal items would never lock. The app reports real input instead, at most every 20 seconds.
- **A backup can be restored without a session while the vault is locked.** Otherwise a damaged vault or a lost keyring entry would block its own repair. It needs the backup's password and secret key, and the replaced file is kept. A hostile program could restore a vault of its own this way, so every request that was waiting then fails, a stored secret key is never replaced, and the wait after wrong passwords goes on.
- **Five wrong passwords start a wait** of 30 seconds, doubling to 5 minutes.
- **`ssp` stays readable until the agent has answered `Hello`**, and protects itself before it asks for values. The agent needs that moment to read which program and folder is asking, and decides then whether the caller is the installed `ssp`.

## Import and export

- **An import file is not shredded when something in it was skipped**, because it may be the only copy of an attachment or SSH key.
- **`ssp import --clean` compares the stored keys with a record made right after the import**, not only names and lengths. A second file with the same names would otherwise look like proof for the first.
- **A duplicate in an import adds its tags, star and old passwords to the item that exists**, so shredding the file loses nothing.
- **Columns of a CSV that are not known are hidden values**, because one may hold recovery codes.
- **A backup is sealed again from the open vault**, so a file that was damaged on the disk never becomes the backup.
- **Every export is read back and compared** before it is written, in both formats.

## Front end

- **TanStack Router with plain Vite**, not TanStack Start: the app has no server, and the smaller setup needs no inline script, which keeps the content policy strict.
- **TypeScript types come from the Rust types**, and a test fails when they differ.
- **The mock exists only in builds with `--mode mock`**, so a release can never show invented data.
