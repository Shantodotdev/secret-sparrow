# Secret Sparrow: developer commands. CI runs the same targets.

.PHONY: help install dev-web dev-desktop build check check-rust check-deny check-web test test-rust test-bindings test-web bindings format fuzz clean

help:
	@echo "Setup"
	@echo "  make install       Install the front end's dependencies"
	@echo ""
	@echo "Development"
	@echo "  make dev-web       Front end alone, with invented data"
	@echo "  make dev-desktop   Desktop app against the running agent"
	@echo "  make bindings      Rewrite the TypeScript types from the Rust ones"
	@echo ""
	@echo "Checks and tests"
	@echo "  make check         Formatting, lints, licenses, advisories and types"
	@echo "  make test          Every test suite"
	@echo "  make fuzz          Fuzz the vault parser for a minute (needs nightly and cargo-fuzz)"
	@echo ""
	@echo "  make build         Release build of the agent, CLI and front end"
	@echo "  make format        Format the whole repository"

install:
	bun install --frozen-lockfile

dev-web:
	bun --filter @secret-sparrow/web dev:mock

build: build-web
	cargo build --locked --release -p sspd -p ssp

build-web:
	bun --filter @secret-sparrow/web build

# --- Checks ---
check:
	@$(MAKE) --no-print-directory --keep-going check-rust check-deny check-web

check-rust:
	cargo fmt --all --check
	cargo clippy --locked --workspace --all-targets -- -D warnings

check-deny:
	cargo deny --locked check

check-web:
	bun --filter @secret-sparrow/web typecheck
	bun run format:check

# --- Tests ---
test:
	@$(MAKE) --no-print-directory --keep-going test-rust test-bindings test-web

test-rust:
	cargo test --locked --workspace

test-bindings:
	cargo test --locked -p ssp-proto --features ts --test bindings

test-web:
	bun --filter @secret-sparrow/web test

bindings:
	UPDATE_BINDINGS=1 cargo test --locked -p ssp-proto --features ts --test bindings

fuzz:
	mkdir -p crates/ssp-core/fuzz/corpus/parse_vault
	cp crates/ssp-core/tests/vectors/vault-v1.ssv crates/ssp-core/fuzz/corpus/parse_vault/
	cd crates/ssp-core/fuzz && cargo +nightly fuzz run parse_vault -- -max_total_time=60

format:
	cargo fmt --all
	bun run format

clean:
	cargo clean
	rm -rf web/dist web/dist-mock
