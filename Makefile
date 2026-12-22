.DEFAULT_GOAL := help

# Frontend installation, checking, testing, and building share node_modules.
.NOTPARALLEL:

FRONTEND_DIR := gallery-frontend
BACKEND_DIR := gallery-backend
NPM ?= npm
CARGO ?= cargo

.PHONY: help init init-frontend init-backend build build-frontend build-backend \
	run dev-backend dev-frontend test test-frontend test-backend \
	check check-frontend check-backend lint frontend-assets

help: ## Show available commands
	@printf 'Usage: make <target>\n\n'
	@awk -F ':.*## ' '/^[a-z][a-z-]*:.*## / { printf "  %-16s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

init: init-frontend init-backend ## Install npm dependencies and fetch locked Rust crates

init-frontend: ## Install frontend dependencies with npm ci
	cd $(FRONTEND_DIR) && $(NPM) ci

init-backend: ## Fetch the dependencies listed in Cargo.lock
	cd $(BACKEND_DIR) && $(CARGO) fetch --locked

build: build-frontend build-backend ## Build the frontend and the release backend

build-frontend: ## Type-check and build the frontend into gallery-frontend/dist
	cd $(FRONTEND_DIR) && $(NPM) run build:only

build-backend: ## Build the release backend
	cd $(BACKEND_DIR) && $(CARGO) build --locked --release --bin urocissa

run: build-frontend ## Run the release app with optional first admin from .env (port 5673)
	cd $(BACKEND_DIR) && UROCISSA_ADMIN_ENV_FILE=../.env $(CARGO) run --locked --release --bin urocissa

dev-backend: frontend-assets ## Run the debug backend for Vite (default port 5673)
	cd $(BACKEND_DIR) && UROCISSA_ADMIN_ENV_FILE=../.env $(CARGO) run --locked --bin urocissa

dev-frontend: ## Start Vite with hot reload on port 5173
	cd $(FRONTEND_DIR) && $(NPM) run dev -- --port 5173 --strictPort

test: test-frontend test-backend ## Run frontend unit tests and Rust tests

test-frontend: ## Run frontend unit tests with Vitest
	cd $(FRONTEND_DIR) && $(NPM) run test:unit

test-backend: frontend-assets ## Run Rust tests with the frontend assets available
	cd $(BACKEND_DIR) && $(CARGO) test --locked

check: check-frontend check-backend ## Check frontend types and compile-check the backend

check-frontend: ## Check frontend types with vue-tsc
	cd $(FRONTEND_DIR) && ./node_modules/.bin/vue-tsc --noEmit

check-backend: ## Compile-check the Rust backend
	cd $(BACKEND_DIR) && $(CARGO) check --locked

lint: ## Lint the frontend with ESLint
	cd $(FRONTEND_DIR) && $(NPM) run lint

.PHONY: admin-init admin-recover docker-admin-init docker-admin-recover
export ADMIN_USER ?= admin

admin-init: ## Create the first administrator interactively (stop native server first)
	cd $(BACKEND_DIR) && $(CARGO) run --locked --release --bin urocissa -- admin init "$$ADMIN_USER"

admin-recover: ## Recover ADMIN_USER interactively with the native server stopped
	cd $(BACKEND_DIR) && $(CARGO) run --locked --release --bin urocissa -- admin recover "$$ADMIN_USER"

docker-admin-init: ## Create the first administrator in the stopped Docker deployment
	python3 docker/manage.py init

docker-admin-recover: ## Recover ADMIN_USER with the Docker service stopped
	python3 docker/manage.py recover

.PHONY: docker-build docker-config docker-run docker-stop docker-restart docker-logs docker-clean

docker-build: ## Build the version.json image locally and prepare the deployment
	python3 docker/manage.py build

docker-config: ## Copy Compose and Nginx, prepare data/ and create missing local TLS certificates
	python3 docker/manage.py config

ifeq ($(MAKECMDGOALS),docker config)
.PHONY: docker config
docker: docker-config
config: docker
	@:
endif

docker-run: ## Start or update the local image with optional first admin from .env
	python3 docker/manage.py run

docker-stop: ## Stop the deployed container
	python3 docker/manage.py stop

docker-restart: ## Restart the deployed container
	python3 docker/manage.py restart

docker-logs: ## Follow the deployed container logs
	python3 docker/manage.py logs

docker-clean: ## Remove the container and network, keeping data and the local image
	python3 docker/manage.py clean

# Rocket mounts dist/assets during startup and in its router test.
frontend-assets:
	@test -f $(FRONTEND_DIR)/dist/index.html && test -d $(FRONTEND_DIR)/dist/assets \
		|| $(MAKE) build-frontend
