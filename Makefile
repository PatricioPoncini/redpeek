TEST_URL ?= redis://127.0.0.1:6379/15

.PHONY: help build release run test test-integration lint fmt check install redis-up redis-down seed seed-bulk seed-demo seed-reset demo-gif

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[31m%-18s\033[0m %s\n", $$1, $$2}'

build: ## Debug build
	cargo build

release: ## Optimized build (target/release/redpeek)
	cargo build --release

run: ## Run against the local Redis
	cargo run -- --url redis://127.0.0.1:6379

test: ## Unit tests (no Redis needed)
	cargo test

test-integration: ## Integration tests against the docker Redis (db 15)
	REDPEEK_TEST_URL=$(TEST_URL) cargo test --test redis_integration

lint: ## rustfmt check + clippy with warnings as errors
	cargo fmt --all -- --check
	cargo clippy --all-targets -- -D warnings

fmt: ## Format the code
	cargo fmt --all

check: lint test test-integration ## Everything CI runs

install: ## Install the binary into ~/.cargo/bin
	cargo install --path . --locked

redis-up: ## Start the dev Redis (docker compose)
	docker compose up -d --wait

redis-down: ## Stop and remove the dev Redis
	docker compose down

seed: ## Load sample data of every type
	./scripts/seed.sh

seed-bulk: ## Sample data + 100k keys to stress-test the UI
	BULK=100000 ./scripts/seed.sh

seed-demo: ## Realistic shop data in db1 + edge cases in db2
	./scripts/seed-demo.sh

seed-reset: ## Wipe the dev Redis and load every sample dataset
	docker compose exec -T redis redis-cli FLUSHALL >/dev/null
	./scripts/seed.sh
	./scripts/seed-demo.sh

demo-gif: release ## Re-record assets/demo.gif (python venv with pyte + Pillow)
	python3 -m venv target/demo-venv && target/demo-venv/bin/pip install -q pyte Pillow
	printf '' > target/empty.toml
	target/demo-venv/bin/python scripts/record_demo.py assets/demo.gif target/release/redpeek -c target/empty.toml
