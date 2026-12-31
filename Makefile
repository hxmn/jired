# Common tasks of jired. Targets call cargo or a script in scripts/.
# Nothing is checked on GitHub: the hooks check a commit and a push, and
# `make pre-release` checks a release (ADR-0086, ADR-0089).

CARGO ?= cargo
# Tests must never touch a developer's real keychain, so they run with the
# keyring off and a passphrase that protects nothing.
TEST_ENV := JIRED_NO_KEYRING=1 JIRED_SECRET_KEY=dev-test-passphrase
# Tests in tests/ that only read the repository.
TREE_TESTS := --test conventions --test layering --test no_secrets --test release_rule \
	--test schema_contract
E2E_TESTS := --test e2e

.DEFAULT_GOAL := help

.PHONY: help
help: ## Show this help
	@grep -hE '^[a-z][a-zA-Z0-9_-]*:.*?## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-20s\033[0m %s\n", $$1, $$2}'

# Development

.PHONY: setup
setup: ## Install the pinned toolchain, Python, cargo-deny and the git hooks
	rustup toolchain install --no-self-update
	uv python install 3.15
	$(CARGO) install cargo-deny --locked
	git config core.hooksPath .githooks
	$(CARGO) fetch --locked

.PHONY: build
build: build-jired build-jired-record ## Build the debug binaries

.PHONY: build-jired
build-jired: ## Build the debug jired
	$(CARGO) build --locked --bin jired

.PHONY: build-jired-record
build-jired-record: ## Build the debug fixture recorder
	$(CARGO) build --locked --features fixtures --bin jired-record

.PHONY: release
release: ## Build the optimised jired
	$(CARGO) build --locked --release --bin jired

.PHONY: run
run: run-jired ## Run jired; pass arguments with ARGS="..."

.PHONY: run-jired
run-jired: ## Run jired; pass arguments with ARGS="..."
	$(CARGO) run --locked --bin jired -- $(ARGS)

.PHONY: run-jired-record
run-jired-record: ## Run the fixture recorder; pass arguments with ARGS="..."
	$(CARGO) run --locked --features fixtures --bin jired-record -- $(ARGS)

.PHONY: docs-build
docs-build: ## Build the API documentation
	$(CARGO) doc --locked --no-deps --document-private-items

.PHONY: docs
docs: docs-build ## Build the API documentation and open it if there is a browser
	scripts/open_docs.py

.PHONY: clean
clean: ## Remove build artifacts
	$(CARGO) clean

# Checks

.PHONY: format
format: ## Format the source tree
	$(CARGO) fmt --all

.PHONY: format-check
format-check: ## Fail if the source tree is not formatted
	$(CARGO) fmt --all -- --check

.PHONY: lint
lint: deny ## Run clippy with warnings denied, and check dependencies, licences and sources
	CARGO_BUILD_WARNINGS=deny $(CARGO) clippy --locked --workspace --all-targets --all-features

.PHONY: audit
audit: ## Check the dependencies for security advisories
	$(CARGO) deny --locked check advisories

.PHONY: test
test: ## Run the fast unit tests (budget: 1 minute)
	$(TEST_ENV) $(CARGO) test --locked --lib --bins $(TREE_TESTS)

.PHONY: test-all
test-all: ## Run all unit tests and doc examples, the slow ones included
	$(TEST_ENV) $(CARGO) test --locked --lib --bins $(TREE_TESTS) -- --include-ignored
	$(TEST_ENV) $(CARGO) test --locked --doc

.PHONY: e2e
e2e: ## Run the fast end-to-end tests (budget: 3 minutes)
	$(TEST_ENV) $(CARGO) test --locked $(E2E_TESTS)

.PHONY: e2e-all
e2e-all: ## Run all end-to-end tests, the slow ones included
	$(TEST_ENV) $(CARGO) test --locked $(E2E_TESTS) -- --include-ignored

.PHONY: deny
deny: ## Check the dependencies' versions, licences and sources
	$(CARGO) deny --locked check bans licenses sources

.PHONY: pre-commit
pre-commit: format-check deny ## Run what the pre-commit hook runs (budget: 10 seconds)

.PHONY: pre-push
pre-push: format-check lint test ## Run what the pre-push hook runs (budget: 1 minute)

.PHONY: pre-release
pre-release: format-check lint audit test-all e2e-all docs-build ## Run every check, before a release

# Installation

.PHONY: install
install: install-jired ## Install jired into ~/.cargo/bin, with bash and zsh completions

.PHONY: install-jired
install-jired: ## Install jired into ~/.cargo/bin, with bash and zsh completions
	$(CARGO) install --path . --locked --bin jired
	scripts/completions.py install

.PHONY: install-jired-record
install-jired-record: ## Install the fixture recorder, a development tool, into ~/.cargo/bin
	$(CARGO) install --path . --locked --features fixtures --bin jired-record

.PHONY: install-completions
install-completions: ## Write the bash and zsh completions into the XDG user directories
	scripts/completions.py install

.PHONY: completions
completions: ## Generate shell completion scripts under target/completions
	scripts/completions.py generate

.PHONY: uninstall
uninstall: ## Remove an installed jired and its completions
	$(CARGO) uninstall jired
	scripts/completions.py remove
