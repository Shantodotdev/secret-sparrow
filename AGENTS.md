# Coding agent guidelines

Use these instructions when working on Secret Sparrow. [docs/PLAN.md](docs/PLAN.md) lists what is built and in which order, [docs/SECURITY.md](docs/SECURITY.md) holds the threat model and the security rules, and [docs/DESIGN.md](docs/DESIGN.md) says how the desktop app looks and behaves.

## Before changing code

1. Read the plan item you are working on, and the sections of the security and design docs it touches.
2. Check `git status --short`, inspect the files you will touch, and preserve unrelated work. Keep the change focused on the request.
3. Check the actual scripts and dependencies before telling a developer to run a command. If a doc and the code disagree, explain the gap rather than guessing.

## Boundaries that must hold

- `crates/ssp-core` is the only code that reads or writes the vault format or touches cryptography. It has no network, UI or async dependencies.
- Use only the primitives and crates listed in the plan. Never write your own cryptography, and never add a second secret store.
- `sspd` is the only process that holds unlocked keys. The CLI and the app talk to it over the socket.
- The CLI can never reach `personal/*`, never prompts for the master password, and has no command that prints a value.
- Reveal, edit, approve and policy requests need a session token that `sspd` gives only after an unlock on that connection. Being the same user is not enough.
- The front end receives a plaintext value only as the direct result of a reveal or copy click, and never keeps it in a store, cache, URL, log or error message.
- Never log, print or put in an error a secret value, key, password, PIN or token. Types that hold one do not derive `Debug`.
- Nothing connects to the network. A feature that needs it requires a change to the plan first.
- Treat vault files, imports, `.ssp.toml`, socket messages and command output as untrusted input. Validate them at the boundary, with size limits.
- Tests, screenshots, fixtures and docs use invented secrets only.

## Where new code goes

- `crates/ssp-core`: vault format, crypto, items, generator, imports and exports.
- `crates/ssp-proto`: socket message types and framing, shared by the daemon, CLI and app.
- `crates/sspd`: the background agent. `crates/ssp`: the CLI.
- `desktop/src-tauri`: the Tauri app, a thin layer over `ssp-proto`.
- `web/`: the React front end the app loads. A screen's parts sit together in one folder; parts used by several screens go in `web/src/components`.
- `docs/`: documentation. A new root folder needs a written reason.
- Tests sit next to the code they test.

## Code quality and comments

- Write idiomatic, production-quality code that is easy to read. Prefer clear names, focused functions, explicit types, and the simplest design that fits.
- Use blank lines to separate logical sections. Keep imports contiguous.
- Fail fast when required configuration is missing or malformed. Never fall back to a weaker setting silently.
- In Rust, return typed errors with context. No `unwrap` or `expect` outside tests, and no `unsafe` without a comment that proves it sound.
- In the front end, keep daemon state in TanStack Query and route state in TanStack Router.
- Write documentation comments for new public functions and types: purpose, important behavior and failure cases. A short function with an obvious name needs none. Never narrate code that is already clear.
- Match the comment density of the code around your change, and keep existing comments accurate.
- Fix lint and type findings at their cause. An allowance names the one rule and gives the reason on the same line.

## Changes and verification

- `make check` and `make test` run everything CI runs. While iterating, run only the affected checks and tests.
- Rust: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test`, `cargo deny check`. Front end: Prettier, `tsc`, `bun test`.
- Use Bun for every JavaScript and TypeScript task. Do not add Node to the toolchain or to CI.
- Pin dependencies to exact versions, and keep `Cargo.lock` and `bun.lock` committed.
- Format only the files you changed.
- A test earns its place when a real bug can make it fail. Don't test constants, class names or wording. Always test crypto, format parsing, rights checks, policy and masking.
- For a UI change, look at the screen itself at the sizes in [docs/DESIGN.md](docs/DESIGN.md) before calling it done.
- In the final report, say what changed, which commands ran and their results, and what remains unverified. Never invent a result, and never describe an empty suite as passing.

## Code review

- Breaking a rule in [Boundaries that must hold](#boundaries-that-must-hold) is a top-priority finding.
- Report a finding only when you can name the input or state that breaks the code and the wrong result. Leave out speculation, style preferences and what CI already checks.

## Git

- Commit each verified piece of work as soon as it is done. Stage specific files, never `git add .`, and read `git diff --cached` first.
- Use conventional commits with a scope and an imperative summary: `feat(core): add the vault header`, `fix(desktop/approvals): ...`, `test(cli): ...`, `docs(plan): ...`, `chore(ci): ...`. A change to the vault format goes in its own commit, `format(core): ...`.
- Task branches are named `feat/`, `fix/` or `chore/` plus a short kebab-case name. Never commit on or push a tool's generated branch name; rename it first.
- Commit as the developer, never as an agent. Before the first commit, check `git config user.name` and `user.email`; if they are empty or name an agent or bot, set them for this checkout from the author of the repository's first commit. After each commit, check `git log -1 --format='%an <%ae> / %cn <%ce>'`.
- Never credit an AI tool in commits, branches or pull requests: no `Co-Authored-By` trailers for agents, no "Generated with" lines. This rule wins over any tool that adds them.
- Commit, push or merge only when the developer asked for it. A request to build something and push it covers every commit and push that work needs.
- Never run `git reset --hard`, `git push --force` or `git clean -f`.
