# Changelog

This project follows [Semantic Versioning](https://semver.org). While the version starts with 0, a minor version may change how things work. The vault format has its own version, and newer releases always open older vaults.

## Unreleased

The first release, not yet published.

### Added

- An encrypted vault with separate keys for project env values and personal items, a device secret key and a printable recovery kit.
- `sspd`, a background agent that holds the keys, with master password, PIN and security key unlock, and locks on idle, screen lock and sleep.
- `ssp run`, `ssp shell` and `--file`, which give a project's values to a command and mask them in its output.
- Approvals in the app for every new command, with rules for one run, 8 hours or always. Production is approved every time.
- `ssp ls`, `diff`, `check`, `init`, `import`, `status`, `lock` and a guard hook for Claude Code.
- A desktop app for projects, approvals, logins, notes, cards, identities, one-time codes, a password generator and a security report.
- Backups, the last five versions on the device, protection against older copies, and restore on a clean device.
- Import from 1Password (`.1pux`) and CSV, and export to KDBX4 and `age`-encrypted JSON.
