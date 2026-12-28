# Developer entry points for jired. Everything here is a thin wrapper over
# cargo. No hosted CI runs any of it: `make ci` before a push is the gate.

CARGO ?= cargo
# Tests must never touch a developer's real keychain, so they run with the
# keyring off and a passphrase that protects nothing.
TEST_ENV := JIRED_NO_KEYRING=1 JIRED_SECRET_KEY=dev-test-passphrase
# Where `make completions` writes generated shell scripts.
COMPLETION_DIR ?= target/completions
SHELLS := bash zsh fish powershell elvish

# Where `make install` puts the completions it refreshes. Both are the XDG user
# directories, so nothing here needs root; override either to point elsewhere.
DATA_HOME := $(if $(XDG_DATA_HOME),$(XDG_DATA_HOME),$(HOME)/.local/share)
BASH_COMPLETION_DIR ?= $(DATA_HOME)/bash-completion/completions
ZSH_COMPLETION_DIR ?= $(DATA_HOME)/zsh/site-functions
# The binary `cargo install` just wrote. Completions are generated from it
# rather than from `cargo run`, so what completes is what got installed.
CARGO_INSTALL_ROOT ?= $(if $(CARGO_HOME),$(CARGO_HOME),$(HOME)/.cargo)
INSTALLED_BIN := $(CARGO_INSTALL_ROOT)/bin/jired

.DEFAULT_GOAL := help

.PHONY: help
help: ## Show this help
	@grep -hE '^[a-z][a-zA-Z0-9_-]*:.*?## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-20s\033[0m %s\n", $$1, $$2}'

.PHONY: setup
setup: ## Install the toolchain components, cargo-deny and the git hooks
	rustup component add rustfmt clippy
	command -v cargo-deny >/dev/null || $(CARGO) install cargo-deny --locked
	git config core.hooksPath .githooks
	$(CARGO) fetch --locked

.PHONY: build
build: ## Build the debug binaries
	$(CARGO) build --all-targets

.PHONY: release
release: ## Build the optimised binary
	$(CARGO) build --release

.PHONY: run
run: ## Run jired; pass arguments with ARGS="..."
	$(CARGO) run --bin jired -- $(ARGS)

.PHONY: check
check: fmt-check lint test ## Run what the pre-commit hook runs

# Integration tests that only read the tree; they cost nothing beside the unit tests.
FAST_TESTS := --test conventions --test dc_spec_contract --test exit_codes \
	--test layering --test release_rule
E2E_TESTS := --test e2e --test interactive --test no_secrets --test schema_contract

.PHONY: test
test: ## Run the fast unit tests (budget: 1 minute)
	$(TEST_ENV) $(CARGO) test --lib --bins $(FAST_TESTS)

.PHONY: test-all
test-all: test ## Run all unit tests, the property suite included
	$(TEST_ENV) $(CARGO) test --test roundtrip

.PHONY: e2e
e2e: ## Run the end-to-end tests (budget: 3 minutes)
	$(TEST_ENV) $(CARGO) test $(E2E_TESTS)

.PHONY: e2e-all
e2e-all: e2e ## Run all end-to-end tests, the scale suite included
	$(TEST_ENV) $(CARGO) test --test scale -- --include-ignored --nocapture

.PHONY: fmt
fmt: ## Format the source tree
	$(CARGO) fmt --all

.PHONY: fmt-check
fmt-check: ## Fail if the source tree is not formatted
	$(CARGO) fmt --all -- --check

.PHONY: lint
lint: ## Run clippy with warnings denied
	$(CARGO) clippy --all-targets -- -D warnings

.PHONY: audit
audit: ## Check advisories, licences and bans (needs cargo-deny)
	$(CARGO) deny check

.PHONY: docs-build
docs-build: ## Build the API documentation
	$(CARGO) doc --no-deps --document-private-items

.PHONY: docs
docs: docs-build ## Build the API documentation and open it if there is a browser
	@page=target/doc/jired/index.html; \
	for opener in xdg-open open; do \
		if command -v $$opener >/dev/null 2>&1; then $$opener $$page >/dev/null 2>&1 && exit 0; fi; \
	done; \
	echo "no browser found; open $$page"

.PHONY: completions
completions: ## Generate shell completion scripts under target/completions
	@mkdir -p $(COMPLETION_DIR)
	@for shell in $(SHELLS); do \
		$(CARGO) run --quiet --bin jired -- completion $$shell > $(COMPLETION_DIR)/jired.$$shell || exit 1; \
		echo "$(COMPLETION_DIR)/jired.$$shell"; \
	done

.PHONY: ci
ci: fmt-check lint test-all e2e-all audit ## Run every check a push should pass

.PHONY: install
install: ## Install jired into ~/.cargo/bin, with bash and zsh completions
	$(CARGO) install --path . --locked --bin jired
	@$(MAKE) --no-print-directory install-completions

# A stale completion script is worse than none: it offers flags the binary no
# longer takes and hides the ones it grew. Rewriting both on every install keeps
# them honest, and writing them unconditionally is also the update path — the
# scripts are generated, so there is nothing of the user's to preserve. Each goes
# through a temporary file, so a failed generation leaves the working script in
# place rather than a truncated one the shell will complain about at every prompt.
.PHONY: install-completions
install-completions: ## Write the bash and zsh completions into the XDG user directories
	@bin='$(INSTALLED_BIN)'; \
	if [ ! -x "$$bin" ]; then bin='$(CARGO) run --quiet --bin jired --'; fi; \
	write() { \
		mkdir -p "$$(dirname "$$2")" || exit 1; \
		$$bin completion "$$1" > "$$2.new" || { rm -f "$$2.new"; exit 1; }; \
		mv "$$2.new" "$$2"; \
		echo "$$2"; \
	}; \
	write bash '$(BASH_COMPLETION_DIR)/jired'; \
	write zsh '$(ZSH_COMPLETION_DIR)/_jired'; \
	if command -v zsh >/dev/null 2>&1 && \
	   ! zsh -c 'print -l -- $$fpath' 2>/dev/null | grep -qxF '$(ZSH_COMPLETION_DIR)'; then \
		echo; \
		echo "that directory is not on the fpath this zsh reports; if completion stays"; \
		echo "quiet, add to ~/.zshrc, before compinit:"; \
		echo "  fpath=($(ZSH_COMPLETION_DIR) \$$fpath)"; \
	fi; \
	echo "start a new shell to pick them up"

.PHONY: uninstall
uninstall: ## Remove an installed jired and its completions
	$(CARGO) uninstall jired
	rm -f '$(BASH_COMPLETION_DIR)/jired' '$(ZSH_COMPLETION_DIR)/_jired'

.PHONY: clean
clean: ## Remove build artifacts
	$(CARGO) clean
	rm -rf $(COMPLETION_DIR)
