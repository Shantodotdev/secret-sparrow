# Contributing

Thanks for looking. [AGENTS.md](AGENTS.md) has the rules for the code, for people and coding agents alike. Read its "Boundaries that must hold" section and [docs/SECURITY.md](docs/SECURITY.md) before you change anything that touches secrets.

## Set up

You need Linux, [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` installs itself), [Bun](https://bun.sh) 1.4.5 and these libraries. On Debian or Ubuntu:

```sh
sudo apt install build-essential pkg-config libsodium-dev libudev-dev \
  libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev
make install
```

`cargo deny` is needed for `make check`: `cargo install cargo-deny --locked`.

## Work on it

- `make dev-web` runs the front end alone with invented data, on http://127.0.0.1:5199. Add `?scenario=` with `empty`, `long`, `locked`, `personal-locked`, `missing`, `damaged`, `rollback`, `errors` or `stopped`, and `&delay=2000` to see the skeletons. `/gallery` shows every component.
- `cargo run -p sspd` runs the agent in a terminal. Set `XDG_DATA_HOME` and `XDG_RUNTIME_DIR` to spare folders first, so it does not touch your own vault.
- `make dev-desktop` runs the app against that agent.
- After a change to `ssp-proto`, run `make bindings` to update the TypeScript types.

## Before a pull request

- `make check` and `make test` pass. They run what CI runs.
- For a change to a screen, look at it at the sizes in [docs/DESIGN.md](docs/DESIGN.md). `node web/scripts/shots.ts /items` takes the screenshots and reports overflow, clipped text and low contrast.
- Use invented secrets only, also in screenshots and issues.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org) with a scope, such as `fix(sspd): ...`. A change to the vault format goes in its own commit.

By contributing you agree that your work is licensed under the [Apache License 2.0](LICENSE).

Please report security problems privately, as [SECURITY.md](SECURITY.md) says.
