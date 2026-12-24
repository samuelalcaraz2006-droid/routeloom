SHELL := /usr/bin/env bash
export PATH := $(HOME)/.cargo/bin:$(HOME)/.local/bin:$(PATH)

.PHONY: check fmt fmt-check clippy test contracts contracts-check typecheck studio-build studio-test hygiene deny release

check: studio-build fmt-check clippy test contracts-check typecheck studio-test hygiene

fmt:
	cargo fmt --all

fmt-check:
	cargo fmt --all -- --check

clippy:
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace

contracts:
	cargo run -p routeloom-model --bin export-contracts

contracts-check: contracts
	git diff --exit-code docs/schemas/v1 apps/studio/src/generated

typecheck:
	pnpm --filter @routeloom/studio typecheck

studio-build:
	pnpm --filter @routeloom/studio build

studio-test:
	pnpm --filter @routeloom/studio test

release: studio-build
	cargo build --release --bin routeloom --bin routeloom-hub

hygiene:
	@for f in LICENSE README.md SECURITY.md CONTRIBUTING.md OPEN_CORE_PLEDGE.md CHANGELOG.md GLOSSARY.md AGENTS.md CODE_OF_CONDUCT.md; do \
		test -f "$$f" || { echo "Missing required file: $$f"; exit 1; }; \
	done
	@if grep -rnE --exclude-dir=.git --exclude-dir=target --exclude-dir=node_modules --exclude='ci.yml' --exclude='CONTRIBUTING.md' --exclude='pull_request_template.md' --exclude='Makefile' '/(home|Users)/[A-Za-z0-9._-]+' .; then \
		echo "Detected hardcoded local machine path(s)!"; \
		exit 1; \
	fi
	@for adr in docs/adr/*.md; do \
		base="$$(basename "$$adr")"; \
		if ! [[ "$$base" =~ ^[0-9]{4}-[a-z0-9-]+\.md$$ ]]; then \
			echo "Invalid ADR filename: $$base"; \
			exit 1; \
		fi; \
		if ! grep -qE '^status: (proposed|accepted|deprecated|superseded by ADR-[0-9]{4})$$' "$$adr"; then \
			echo "Missing or invalid status frontmatter in: $$adr"; \
			exit 1; \
		fi; \
	done
	@echo "HYGIENE_OK"

deny:
	@if command -v cargo-deny >/dev/null 2>&1; then \
		cargo deny check; \
	elif [ "$${CI:-}" = "true" ]; then \
		echo "cargo-deny is required in CI"; \
		exit 1; \
	else \
		echo "cargo-deny not installed; skipping local license/advisory check."; \
	fi
