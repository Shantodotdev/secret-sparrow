# Secret Sparrow

A local, encrypted vault for your passwords and your projects' env values, built with Rust and Tauri for Linux.

- **Personal passwords** stay in the desktop app, where only you can open them.
- **Env values** reach your dev servers and tests through `ssp run`, so no worktree needs a `.env` file and coding agents don't have to see a value.
- **Everything is local.** No account, no server, and nothing connects to the network.

![The app asks before a command gets a project's values](docs/images/approval.png)

> **No outside security audit.** Nobody outside this young project has reviewed it. Read [what it does not protect against](docs/SECURITY.md#what-it-does-not-protect-against) before you store real secrets in it, and keep another copy of what you cannot lose.

## How it works

| Part           | What it does                                                       |
| -------------- | ------------------------------------------------------------------ |
| `sspd`         | The background agent. The only process that holds unlocked keys.   |
| `ssp`          | The command line. Runs commands with values, and never prints one. |
| Secret Sparrow | The desktop app. Unlocks, shows, edits and approves.               |

When a command wants a project's values, the app shows the command, the folder, the program that asks and the keys. You allow it once, for 8 hours or always. Production stages ask for your PIN, security key or password every time. Values are masked in the command's output, so they stay out of an agent's context.

![A project's keys, masked](docs/images/project.png)

![Personal items](docs/images/items.png)

## Install

There are no published packages yet, so you build it. You need [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` is picked up by itself), [Bun](https://bun.sh), and on Ubuntu or Debian:

```sh
sudo apt install build-essential pkg-config libsodium-dev libudev-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
```

Then:

```sh
git clone https://github.com/Shantodotdev/secret-sparrow
cd secret-sparrow
make install        # the front end's dependencies
make build          # release build, takes several minutes
make install-linux  # copies it to ~/.local and starts the agent
```

`make install-linux` needs no root. It prints one more command, which gives your user access to a FIDO2 security key. `make bundle` builds a `.deb` and an AppImage instead.

To remove it, run `systemctl --user disable --now sspd`, then delete `sspd`, `ssp` and `secret-sparrow` from `~/.local/bin`. Your vault stays in `~/.local/share/secret-sparrow`.

## First use

1. Open Secret Sparrow and choose a master password.
2. Save the recovery kit and print it. A new device needs the kit and your master password. Without both, nobody can open the vault, you included.
3. Set a PIN for quick unlocks if you like.
4. Bring your data: a 1Password `.1pux` file or a CSV in the app, or the env files of a repository from the terminal:

```sh
cd ~/code/my-app
ssp import --find          # lists the env files of every worktree
ssp import .env --stage dev
ssp run -- bun run dev     # approve it in the app
ssp import --clean         # deletes imported files once a run has worked
```

`ssp import` writes a `.ssp.toml` with the names of the keys. It holds no values, so commit it.

5. Choose a backup folder under Settings, Backup.

## Commands

| Command                                  | What it does                                                                                     |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `ssp run [--stage dev] -- <command>`     | Runs a command with the project's values                                                         |
| `ssp run --file .env.local -- <command>` | Also writes them to a private file while the command runs                                        |
| `ssp shell`                              | Opens your shell with the values                                                                 |
| `ssp ls`, `ssp projects`                 | Lists keys (masked) and projects                                                                 |
| `ssp diff dev prod`                      | Compares two stages by fingerprint                                                               |
| `ssp check`                              | Compares `.ssp.toml` with the vault                                                              |
| `ssp init`                               | Writes `.ssp.toml` for this repository                                                           |
| `ssp import`                             | Moves env files into the vault                                                                   |
| `ssp install-hook`                       | Adds a [guard hook](docs/HOOK.md) to Claude Code that points it to `ssp` instead of `.env` files |
| `ssp status`, `ssp lock`                 | Shows the state, locks everything                                                                |

`ssp <command> --help` lists every option.

## Limits

- A command you approve gets the real values. It can send them anywhere, or write them where an agent reads them. Masking hides values that are printed as they are, and common encodings of them. It does not stop a program that changes them first.
- It does not protect against malware that runs as your user, or as root, while the vault is open.
- Linux only. macOS and Windows are prepared for, and not built.
- No sync and no browser extension. Both are [planned](docs/PLAN.md).

[docs/SECURITY.md](docs/SECURITY.md) has the full threat model. To report a security problem, see [SECURITY.md](SECURITY.md).

## Documentation

- [Architecture](docs/ARCHITECTURE.md), [decisions](docs/DECISIONS.md) and [measurements](docs/PERFORMANCE.md)
- [Design of the desktop app](docs/DESIGN.md)
- [Vault exports](docs/EXPORT_FORMAT.md), which you can open without Secret Sparrow
- [Plan](docs/PLAN.md) and [changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md)

## License

[Apache License 2.0](LICENSE)
