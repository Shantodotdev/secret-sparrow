# Secret Sparrow

A local, encrypted vault for your passwords and your projects' env values, built with Rust and Tauri.

- **Personal passwords** stay in the desktop app, where only you can open them.
- **Env values** reach your dev servers and tests through `ssp run`, so no worktree needs a `.env` file and coding agents never have to see a value.

> **In development.** The first release is being built and has had no outside security audit. Don't store real secrets in it yet.

## Documentation

- [docs/PLAN.md](docs/PLAN.md): what is being built, in order.
- [docs/SECURITY.md](docs/SECURITY.md): what it protects against, and what it does not.
- [docs/DESIGN.md](docs/DESIGN.md): how the desktop app looks and behaves.
- [AGENTS.md](AGENTS.md): rules for working on the code.

To report a security problem, see [SECURITY.md](SECURITY.md).

## License

[Apache License 2.0](LICENSE)
