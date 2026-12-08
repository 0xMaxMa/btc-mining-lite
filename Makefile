.DEFAULT_GOAL := help

# Every recipe needs sh and awk. make started from PowerShell or cmd has no POSIX shell and fails with a
# CreateProcess error, so stop early with a clear message. Cygwin and Git Bash pass this check.
ifeq ($(OS),Windows_NT)
ifneq ($(shell sh -c "echo ok" 2>&1),ok)
$(error This Makefile needs a POSIX shell. On Windows, run make from Cygwin or Git Bash, not PowerShell or cmd)
endif
endif

NETWORK ?= mainnet
STATE_DIR ?= $(CURDIR)/datadir
WALLET_FILE ?= $(STATE_DIR)/wallet-$(NETWORK).txt
LOG_FILE ?= $(STATE_DIR)/miner-$(NETWORK).log
export NETWORK CORES CPU_PERCENT STATE_DIR WALLET_FILE LOG_FILE
export BTC_ADDRESS RPC_URL COOKIE GPU GPU_BATCH_SIZE GPU_THREADS GPU_PERCENT

.PHONY: help build check create-wallet run background logs
help: ## Show commands and settings
	@awk 'BEGIN {print "btc-mining-lite\n"} /^[a-z-]+:.*## / {split($$0, a, "## "); split(a[1], b, ":"); printf "  %-15s %s\n", b[1], a[2]}' "$(firstword $(MAKEFILE_LIST))"
	@printf '\n  NETWORK=mainnet|testnet|testnet4|regtest   CPU and GPU settings come from STATE_DIR/miner.json.\n  WALLET_FILE, BTC_ADDRESS, RPC_URL, COOKIE and LOG_FILE override defaults.\n  GPU_BATCH_SIZE sets the maximum nonce attempts per GPU batch.\n  Example: make run CORES=2 CPU_PERCENT=20\n'

build: ## Build the optimized CLI
	@cargo build --release --locked

check: ## Check formatting, lint and run tests
	@cargo fmt --check
	@cargo clippy --all-targets --locked -- -D warnings
	@cargo test --locked

create-wallet: build ## Generate a private 24-word seed file and print its receiving address
	@umask 077; mkdir -p "$$STATE_DIR" && exec ./target/release/btc-mining-lite create-wallet --network "$$NETWORK" --output "$$WALLET_FILE"

.PHONY: config
config: ## Create STATE_DIR/miner.json with the default CPU and GPU settings on first use
	@sh scripts/init-miner-config.sh "$$STATE_DIR"

run background: build config
	@set -eu; umask 077; mkdir -p "$$STATE_DIR"; \
	address=$${BTC_ADDRESS:-}; \
	if [ -z "$$address" ] && [ -r "$$WALLET_FILE" ]; then address=$$(awk -F= '$$1 == "address" {print $$2; exit}' "$$WALLET_FILE"); fi; \
	if [ -z "$$address" ]; then echo 'Set BTC_ADDRESS or run make create-wallet first.' >&2; exit 2; fi; \
	set -- --network "$$NETWORK" --address "$$address" --log-file "$$LOG_FILE"; \
	if [ -n "$${RPC_URL:-}" ]; then set -- "$$@" --rpc-url "$$RPC_URL"; fi; \
	if [ -n "$${COOKIE:-}" ]; then set -- "$$@" --cookie "$$COOKIE"; \
	elif [ "$$NETWORK" = mainnet ] && [ -d "$$STATE_DIR/node" ] && [ -z "$${RPC_URL:-}$${BTC_RPC_USER:-}$${BTC_RPC_PASSWORD:-}" ]; then set -- "$$@" --cookie "$$STATE_DIR/node/.cookie"; fi; \
	if [ "$@" = background ]; then set -- "$$@" --background; fi; \
	exec ./target/release/btc-mining-lite "$$@"

run: ## Mine with the single-screen dashboard and a rotating log
background: ## Start a detached miner and print its PID and stop command

logs: ## Follow the miner log across rotation
	@tail -F "$$LOG_FILE"

.PHONY: solo stop
solo: build config ## Start a local pruned mainnet node, wallet and solo dashboard in one command
	@sh scripts/solo.sh

stop: ## Stop the make solo miner and its Bitcoin Core node, and wait for Core to finish writing
	@sh scripts/stop.sh

.PHONY: docker-up docker-stat docker-down
docker-up: config ## Start the Docker node and miner using the CPU and GPU settings in miner.json
	@umask 077; mkdir -p "$$STATE_DIR/node" && BTC_BUDGET_REVISION=$$(cksum < "$$STATE_DIR/miner.json") sh scripts/compose.sh up -d --build --wait

docker-stat: ## Attach to the miner dashboard (detach with Ctrl+P then Ctrl+Q)
	@sh scripts/compose.sh attach --detach-keys=ctrl-p,ctrl-q miner

docker-down: ## Stop the Docker miner and node, preserving their bind-mounted files
	@sh scripts/compose.sh down
