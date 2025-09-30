# fn-matcher (Rust + Axum + PostgreSQL + Kafka)

.PHONY: help run dev build test docker-up docker-down migrate fmt lint check tidy e2e-test

# Default target
help:
	@echo "fn-matcher service commands:"
	@echo "  run                    Start matcher service"
	@echo "  dev                    Start with cargo watch (live reload)"
	@echo "  build                  Build release binary"
	@echo "  test                   Run all E2E tests"
	@echo "  docker-up              Start local development environment"
	@echo "  docker-down            Stop local development environment"
	@echo "  migrate                Run database migrations"
	@echo "  fmt                    Format code with rustfmt"
	@echo "  lint                   Run clippy linter"
	@echo "  check                  Type checking"
	@echo "  tidy                   Clean up dependencies"
	@echo "  e2e-test               Complete E2E test suite"

# Development
run:
	cargo run

dev:
	cargo watch -x run

build:
	cargo build --release

# Testing
test:
	cargo test

e2e-test: docker-up
	@echo "Running E2E tests..."
	cargo test --test e2e_tests
	$(MAKE) docker-down

# Docker environment
docker-up:
	docker-compose up -d
	@echo "Waiting for services to be ready..."
	sleep 10

docker-down:
	docker-compose down

# Database
migrate:
	sqlx migrate run

# Code quality
fmt:
	cargo fmt

lint:
	cargo clippy -- -D warnings

check:
	cargo check

tidy:
	cargo clean