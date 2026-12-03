# rustashop developer targets

SHELL := /bin/bash
ROOT := $(abspath .)
CARGO ?= cargo
CLIPPY_FLAGS := -D warnings -D clippy::all -D clippy::pedantic -D clippy::nursery
RUSTDOCFLAGS ?= -D warnings
API_BIND ?= 127.0.0.1:8080
MCP_ADDR ?= 127.0.0.1:8090
DATABASE_URL ?= postgres://rustashop:rustashop@127.0.0.1:5432/rustashop
OPENAPI_OUT ?= openapi/openapi.json
SHOP_ANGULAR_DIR := shops/angular
SHOP_ANGULAR_PORT ?= 4242
ADMIN_ANGULAR_DIR := admin/angular
ADMIN_ANGULAR_PORT ?= 4250
SHOP_SERENADE_DIR := shops/serenade
SHOP_SSG_DIR := shops/serenade/ssg
SHOP_SERENADE_PORT ?= 4181
SHOP_SERENADE_ADDR ?= 127.0.0.1
ADMIN_SERENADE_DIR := admin/serenade
ADMIN_SERENADE_PORT ?= 4251
ADMIN_SERENADE_ADDR ?= 127.0.0.1
ADMIN_TAURI_DIR := admin/tauri
SHOP_TAURI_DIR := shops/tauri
OPS_GPUI_DIR := ops/gpui
POS_GPUI_DIR := pos/gpui
TRUNK_BIN ?= $(HOME)/.cargo/bin/trunk
TRUNK ?= env -u NO_COLOR $(TRUNK_BIN)
# Compose file lives under docker/; project name keeps container names stable.
COMPOSE := docker compose -f docker/compose.yml --project-directory $(ROOT)
# Set FORCE=1 to re-run npm install even when node_modules exists.
FORCE ?= 0
CVE_LITE_CLI := cve-lite-cli@1.33.0
ARGS ?=

# Published API image (local compose still tags rustashop-api:local).
HUB_IMAGE ?= interchouette/rustashop
GHCR_PERSONAL_IMAGE ?= ghcr.io/groussac/rustashop
GHCR_WORKER_IMAGE ?= ghcr.io/interchouette/rustashop
GHCR_ORG_IMAGE ?= ghcr.io/interchouette-itc/rustashop
DOCKERFILE ?= docker/Dockerfile
DOCKER_BUILDKIT ?= 1
TAG ?= latest
APP_VERSION ?= $(shell awk '/^version = /{gsub(/"/, "", $$3); print $$3; exit}' Cargo.toml)
CI ?= 0

.DEFAULT_GOAL := help

.PHONY: help check test test-workspace test-shops test-shop-angular test-shop-serenade test-admin-serenade test-admin-tauri test-shop-tauri test-ops-gpui test-pos-gpui lint lint-shop-angular lint-admin-angular lint-shop-serenade lint-admin-serenade lint-admin-tauri lint-shop-tauri lint-ops-gpui lint-pos-gpui lint-install format format-check check-sql-safety doc doc-open doc-clean openapi openapi-check run-api run-api-universal run-mcp run-mcp-http console worker clean db-up db-down db-psql db-wait db-migrate db-migrate-seaorm db-seed db-reset stack-up shop-angular admin-angular shop-serenade shop-ssg admin-serenade admin-tauri build-admin-tauri shop-tauri build-shop-tauri ops-gpui pos-gpui install-ui install-dev install-cli audit deny audit-npm audit-all coverage coverage-summary coverage-html tarpaulin machete outdated fuzz fuzz-build geiger coverage-js ci extensions-fixture sandbox-quote-rust-fixture \
	docker-build docker-build-no-cache docker-build-dev docker-push-dev \
	docker-push-dev-hub docker-push-dev-ghcr-personal docker-push-dev-ghcr-itc \
	docker-push-release docker-push-release-hub \
	docker-push-release-ghcr-personal docker-push-release-ghcr-itc

SEAORM_PACKAGES := -p rustashop-persist -p rustashop-persist-seaorm -p rustashop-api
SEAORM_FEATURES := --no-default-features --features persist-seaorm

help:
	@echo "rustashop targets"
	@echo ""
	@echo "  make check      cargo check --workspace, then SeaORM features"
	@echo "  make test       workspace + SeaORM tests, then make test-shops"
	@echo "  make test-workspace  cargo test --workspace, then SeaORM feature tests"
	@echo "  make test-shops Angular shop npm test + Leptos shop + Leptos admin cargo test"
	@echo "  make extensions-fixture  rebuild pricing-adjust component wasm (needs wasm-tools)"
	@echo "  make sandbox-quote-rust-fixture  rebuild Rust WASI quote.wasm for Wasmer sandbox"
	@echo "  make coverage         cargo llvm-cov lcov → coverage/lcov.info (needs DATABASE_URL; CI / Codecov)"
	@echo "  make coverage-summary cargo llvm-cov --summary-only"
	@echo "  make coverage-html    cargo llvm-cov HTML → coverage/html/"
	@echo "  make tarpaulin        cargo tarpaulin → coverage/tarpaulin/ (local alternate)"
	@echo "  make machete          cargo machete (unused deps)"
	@echo "  make outdated         cargo outdated --workspace"
	@echo "  make fuzz             cargo +nightly fuzz run $(FUZZ_TARGET) (FUZZ_TIME=$(FUZZ_TIME)s)"
	@echo "  make fuzz-build       cargo +nightly fuzz build"
	@echo "  make geiger           cargo geiger (unsafe dependency audit)"
	@echo "  make coverage-js Vitest coverage for shop, admin, and install → coverage/*-lcov.info"
	@echo "  make lint       fmt check + SQL safety + clippy (workspace + Leptos shop/admin) + Angular lint (when node_modules present)"
	@echo "  make ci         lint + test + doc + audit + deny (local mirror of core CI jobs before opening a PR)"
	@echo "  make check-sql-safety  cargo test: deny format!-built SQL in persist crates"
	@echo "  make doc        rustdoc → docs/api-rust/ (-D warnings)"
	@echo "  make doc-open   build docs and open docs/api-rust/index.html"
	@echo "  make openapi    write $(OPENAPI_OUT) from utoipa"
	@echo "  make openapi-check  regenerate OpenAPI and fail if $(OPENAPI_OUT) drifts"
	@echo "  make shop-angular  serve Angular shop ($(SHOP_ANGULAR_DIR), port $(SHOP_ANGULAR_PORT); FORCE=1 reinstalls; RUSTASHOP_BASE_HREF=/)"
	@echo "  make admin-angular serve Angular admin ($(ADMIN_ANGULAR_DIR), port $(ADMIN_ANGULAR_PORT); FORCE=1 reinstalls)"
	@echo "  make shop-serenade  serve Serenade shop (Trunk UI) ($(SHOP_SERENADE_DIR), port $(SHOP_SERENADE_PORT))"
	@echo "  make shop-ssg             Serenade shop SSG (Trunk dist + prerender; needs API)"
	@echo "  make run-api-universal    API + Universal FO HTML on $(API_BIND) (needs Trunk dist; RUSTASHOP_SHOP_MODE=universal)"
	@echo "  make admin-serenade  serve Serenade admin SPA ($(ADMIN_SERENADE_DIR), port $(ADMIN_SERENADE_PORT))"
	@echo "  make admin-tauri            Trunk + debug Tauri admin desktop ($(ADMIN_TAURI_DIR))"
	@echo "  make build-admin-tauri      Trunk release + release Tauri admin binary (no open)"
	@echo "  make test-admin-tauri       cargo check admin Tauri crate (no GUI)"
	@echo "  make lint-admin-tauri       clippy admin Tauri crate"
	@echo "  make shop-tauri             Trunk + debug Tauri shop desktop ($(SHOP_TAURI_DIR))"
	@echo "  make build-shop-tauri       Trunk release + release Tauri shop binary (no open)"
	@echo "  make test-shop-tauri        cargo check shop Tauri crate (no GUI)"
	@echo "  make lint-shop-tauri        clippy shop Tauri crate"
	@echo "  make ops-gpui               Run GPUI ops / logistics desktop ($(OPS_GPUI_DIR); needs RUSTASHOP_ADMIN_API_TOKEN)"
	@echo "  make test-ops-gpui          cargo test ops GPUI crate (no window)"
	@echo "  make lint-ops-gpui          clippy ops GPUI crate"
	@echo "  make pos-gpui               Run GPUI POS desktop ($(POS_GPUI_DIR))"
	@echo "  make test-pos-gpui          cargo test POS GPUI crate (no window)"
	@echo "  make lint-pos-gpui          clippy POS GPUI crate"
	@echo "  make install-ui  build Vite+Vue install funnel into install/dist (API serves /install when present)"
	@echo "  make install-dev Vite dev server for install UI (proxies /install/api via RUSTASHOP_API_PROXY / RUSTASHOP_BIND)"
	@echo "  make install-cli run rustashop-install (writes DATABASE_URL + admin secrets to .env; then mv install install.off)"
	@echo "  make format     cargo fmt"
	@echo "  make audit      cargo audit"
	@echo "  make deny       cargo deny check"
	@echo "  make audit-npm  npm audit + cve-lite + malware IoC (shop/admin/install)"
	@echo "  make audit-all  audit + deny + audit-npm"
	@echo "  make run-api    start Actix API on the host (RUSTASHOP_BIND, default $(API_BIND))"
	@echo "  make run-mcp    start rustashop-mcp over stdio"
	@echo "  make run-mcp-http start rustashop-mcp Streamable HTTP (RUSTASHOP_MCP_ADDR, default $(MCP_ADDR))"
	@echo "  make console    Serenade console (ARGS='serenade:about' / list / messenger:consume …)"
	@echo "  make worker     messenger:consume (Redis multi-process; pass ARGS='--once' for empty drain)"
	@echo "  make db-up      start Postgres via docker compose"
	@echo "  make db-down    stop the compose project (Postgres and API if started)"
	@echo "  make stack-up   build and start Postgres + migrate + API"
	@echo "  make db-psql    psql shell (needs db-up)"
	@echo "  make db-migrate run SQLx migrations (needs db-up, DATABASE_URL)"
	@echo "  make db-migrate-seaorm run SeaORM migrations (needs db-up, DATABASE_URL)"
	@echo "  make db-seed    load catalog seed (idempotent; never drops data)"
	@echo "  make db-reset   DROP SCHEMA public + migrate (requires CONFIRM=YES)"
	@echo "  make docker-build       Build $(HUB_IMAGE):$(TAG) (+ :$(APP_VERSION))"
	@echo "  make docker-build-dev   Build and tag :dev (Hub + GHCR names)"
	@echo "  make docker-push-dev    Push :dev (local interactive logins)"
	@echo "  make docker-push-release  Push :$(APP_VERSION) + :latest (split targets for CI)"
	@echo "  make clean      cargo clean"
	@echo ""
	@echo "Overrides: API_BIND=$(API_BIND) SHOP_ANGULAR_PORT=$(SHOP_ANGULAR_PORT) ADMIN_ANGULAR_PORT=$(ADMIN_ANGULAR_PORT) SHOP_SERENADE_PORT=$(SHOP_SERENADE_PORT) RUSTASHOP_API_PROXY FORCE=$(FORCE) CONFIRM= HUB_IMAGE=$(HUB_IMAGE) APP_VERSION=$(APP_VERSION)"

check:
	cd $(ROOT) && $(CARGO) check --workspace
	cd $(ROOT) && $(CARGO) check $(SEAORM_PACKAGES) $(SEAORM_FEATURES)

test-workspace:
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) $(CARGO) test --workspace
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) $(CARGO) test $(SEAORM_PACKAGES) $(SEAORM_FEATURES)

## All shop hosts (Angular + Leptos). Required by `make test` / `make ci`.
test-shop-angular:
	@set -e; \
	cd $(ROOT)/$(SHOP_ANGULAR_DIR) && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		npm test

test-shop-serenade:
	cd $(ROOT)/$(SHOP_SERENADE_DIR) && $(CARGO) test

test-admin-serenade:
	cd $(ROOT)/$(ADMIN_SERENADE_DIR) && $(CARGO) test

## Compiles the admin Tauri host (no window). Needs system WebKitGTK on Linux.
test-admin-tauri:
	cd $(ROOT)/$(ADMIN_TAURI_DIR) && $(CARGO) check

## Compiles the shop Tauri host (no window). Needs system WebKitGTK on Linux.
test-shop-tauri:
	cd $(ROOT)/$(SHOP_TAURI_DIR) && $(CARGO) check

## Unit tests for the GPUI ops host (HTTP helpers; no window).
test-ops-gpui:
	cd $(ROOT)/$(OPS_GPUI_DIR) && $(CARGO) test

## Unit tests for the GPUI POS host (journal + sale; no window).
test-pos-gpui:
	cd $(ROOT)/$(POS_GPUI_DIR) && $(CARGO) test

test-shops: test-shop-angular test-shop-serenade test-admin-serenade

test: test-workspace test-shops

## Rebuild the checked-in pricing-adjust Component Model fixture (issue #35).
extensions-fixture:
	cd $(ROOT)/extensions/fixtures/pricing-adjust && \
		$(CARGO) build --target wasm32-unknown-unknown --release && \
		wasm-tools component new \
			target/wasm32-unknown-unknown/release/rustashop_pricing_adjust_fixture.wasm \
			-o pricing_adjust.component.wasm

## Rebuild the checked-in Rust WASI Wasmer quote fixture (issue #163).
sandbox-quote-rust-fixture:
	cd $(ROOT)/extensions/fixtures/wasmer-quote-rust && \
		$(CARGO) build --target wasm32-wasip1 --release && \
		cp target/wasm32-wasip1/release/quote.wasm quote.wasm

## Local mirror of core CI jobs. Run before every PR create/update (see .cursor/rules/rustashop-ci-before-pr.mdc).
ci: lint test doc openapi-check audit deny

## Requires `cargo install cargo-llvm-cov`. Writes `coverage/lcov.info` (CI / Codecov).
## Uses the stable toolchain so llvm-cov finds instrumented objects.
## Integration tests need DATABASE_URL (make db-up).
## Bins match Codecov ignore paths so local lcov stays aligned.
COVERAGE_IGNORE := /src/bin/|/src/main\.rs$$

coverage:
	cd $(ROOT) && mkdir -p coverage && DATABASE_URL=$(DATABASE_URL) RUSTUP_TOOLCHAIN=stable $(CARGO) llvm-cov --workspace --locked \
		--exclude rustashop-persist-seaorm --lcov \
		--ignore-filename-regex '$(COVERAGE_IGNORE)' \
		--output-path coverage/lcov.info
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) RUSTUP_TOOLCHAIN=stable $(CARGO) llvm-cov $(SEAORM_PACKAGES) $(SEAORM_FEATURES) --locked --lcov \
		--ignore-filename-regex '$(COVERAGE_IGNORE)' \
		--output-path coverage/lcov-seaorm.info

## Terminal summary only (default features workspace; needs DATABASE_URL for integration).
coverage-summary:
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) RUSTUP_TOOLCHAIN=stable $(CARGO) llvm-cov --workspace --locked --summary-only \
		--exclude rustashop-persist-seaorm \
		--ignore-filename-regex '$(COVERAGE_IGNORE)'

## HTML report → `coverage/html/` (default features workspace).
coverage-html:
	cd $(ROOT) && mkdir -p coverage && DATABASE_URL=$(DATABASE_URL) RUSTUP_TOOLCHAIN=stable $(CARGO) llvm-cov --workspace --locked --html \
		--exclude rustashop-persist-seaorm \
		--ignore-filename-regex '$(COVERAGE_IGNORE)' \
		--output-dir coverage/html

## Alternate local coverage via tarpaulin (not used by CI; Codecov stays on llvm-cov).
## Requires `cargo install cargo-tarpaulin`. Needs DATABASE_URL for integration tests.
tarpaulin:
	cd $(ROOT) && mkdir -p coverage/tarpaulin && DATABASE_URL=$(DATABASE_URL) $(CARGO) tarpaulin --workspace --locked \
		--exclude rustashop-persist-seaorm \
		--exclude-files '**/src/bin/*' '**/src/main.rs' \
		--out Html --out Xml --output-dir coverage/tarpaulin

## Unused workspace dependencies. Requires `cargo install cargo-machete`.
machete:
	cd $(ROOT) && $(CARGO) machete

## Outdated crates report. Requires `cargo install cargo-outdated`.
outdated:
	cd $(ROOT) && $(CARGO) outdated --workspace

## Default fuzz target: AdminApiPrefix::parse (operator URI segment).
## Requires nightly + `cargo install cargo-fuzz`. Override: FUZZ_TARGET=… FUZZ_TIME=…
FUZZ_TARGET ?= admin-prefix
FUZZ_TIME ?= 10

fuzz-build:
	cd $(ROOT) && cargo +nightly fuzz build

fuzz:
	cd $(ROOT) && cargo +nightly fuzz run $(FUZZ_TARGET) -- -max_total_time=$(FUZZ_TIME)

## Unsafe Rust surface in deps + workspace. Requires `cargo install cargo-geiger`.
geiger:
	cd $(ROOT) && $(CARGO) geiger --workspace

## Vitest coverage for shop, admin, and install. Writes coverage/*-lcov.info.
coverage-js:
	cd $(ROOT) && mkdir -p coverage
	@set -e; \
	cd $(ROOT)/$(SHOP_ANGULAR_DIR) && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		npm run test:coverage && \
		cp -f coverage/shop-angular/lcov.info $(ROOT)/coverage/shop-lcov.info
	@set -e; \
	cd $(ROOT)/$(ADMIN_ANGULAR_DIR) && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		npm run test:coverage && \
		cp -f coverage/admin-angular/lcov.info $(ROOT)/coverage/admin-lcov.info
	@set -e; \
	cd $(ROOT)/install && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		npm run test:coverage && \
		cp -f coverage/lcov.info $(ROOT)/coverage/install-lcov.info

format:
	cd $(ROOT) && $(CARGO) fmt

format-check:
	cd $(ROOT) && $(CARGO) fmt --check

check-sql-safety:
	cd $(ROOT) && $(CARGO) test -p rustashop-persist-sqlx --test sql_safety

# Angular shop eslint. Skips only when node_modules is missing (fresh clone without npm install).
lint-shop-angular:
	@if [ ! -d "$(ROOT)/$(SHOP_ANGULAR_DIR)/node_modules" ]; then \
		echo "skip lint-shop-angular: $(SHOP_ANGULAR_DIR)/node_modules missing (npm install or make shop-angular)"; \
	else \
		cd $(ROOT)/$(SHOP_ANGULAR_DIR) && npm run lint; \
	fi

# Angular admin eslint. Same skip rule as shop.
lint-admin-angular:
	@if [ ! -d "$(ROOT)/$(ADMIN_ANGULAR_DIR)/node_modules" ]; then \
		echo "skip lint-admin-angular: $(ADMIN_ANGULAR_DIR)/node_modules missing (npm install or make admin-angular)"; \
	else \
		cd $(ROOT)/$(ADMIN_ANGULAR_DIR) && npm run lint; \
	fi

# Serenade shop clippy (standalone Cargo workspace under shops/serenade).
lint-shop-serenade:
	cd $(ROOT)/$(SHOP_SERENADE_DIR) && $(CARGO) clippy --all-targets -- $(CLIPPY_FLAGS)

# Serenade admin clippy (standalone Cargo workspace under admin/serenade).
lint-admin-serenade:
	cd $(ROOT)/$(ADMIN_SERENADE_DIR) && $(CARGO) clippy --all-targets -- $(CLIPPY_FLAGS)

# Admin Tauri clippy (standalone Cargo workspace under admin/tauri).
lint-admin-tauri:
	cd $(ROOT)/$(ADMIN_TAURI_DIR) && $(CARGO) clippy --all-targets -- $(CLIPPY_FLAGS)

# Shop Tauri clippy (standalone Cargo workspace under shops/tauri).
lint-shop-tauri:
	cd $(ROOT)/$(SHOP_TAURI_DIR) && $(CARGO) clippy --all-targets -- $(CLIPPY_FLAGS)

# Ops GPUI clippy (standalone Cargo workspace under ops/gpui).
lint-ops-gpui:
	cd $(ROOT)/$(OPS_GPUI_DIR) && $(CARGO) clippy --all-targets -- $(CLIPPY_FLAGS)

# POS GPUI clippy (standalone Cargo workspace under pos/gpui).
lint-pos-gpui:
	cd $(ROOT)/$(POS_GPUI_DIR) && $(CARGO) clippy --all-targets -- $(CLIPPY_FLAGS)

lint-install:
	@if [ ! -d "$(ROOT)/install/node_modules" ]; then \
		echo "skip lint-install: install/node_modules missing (make install-ui)"; \
	else \
		cd $(ROOT)/install && npm run build; \
	fi

lint: format-check check-sql-safety lint-shop-angular lint-admin-angular lint-shop-serenade lint-admin-serenade lint-install
	cd $(ROOT) && $(CARGO) clippy --workspace --all-targets -- $(CLIPPY_FLAGS)
	cd $(ROOT) && $(CARGO) clippy $(SEAORM_PACKAGES) --all-targets $(SEAORM_FEATURES) -- $(CLIPPY_FLAGS)

## Requires `cargo install cargo-audit`.
## RUSTSEC-2026-0258: actix-http 3.x pins h2 0.3; fix is only on h2 >= 0.4.16.
## zip 3.x is a build-dep of utoipa-swagger-ui 9; no release yet accepts zip >=9.
audit:
	cd $(ROOT) && $(CARGO) audit \
		--ignore RUSTSEC-2026-0258 \
		--ignore RUSTSEC-2026-0594

## Requires `cargo install cargo-deny`.
deny:
	cd $(ROOT) && $(CARGO) deny check

audit-npm:
	@set -e; \
	for d in $(SHOP_ANGULAR_DIR) $(ADMIN_ANGULAR_DIR) install; do \
		echo "==> $$d"; \
		cd $(ROOT)/$$d; \
		if [ ! -d node_modules ]; then npm ci; fi; \
		npm audit --audit-level=high --omit=dev; \
		NPM_CONFIG_MIN_RELEASE_AGE=0 npx --yes --package=$(CVE_LITE_CLI) cve-lite . --fail-on high; \
	done; \
	cd $(ROOT) && node scripts/npm-malware-scan.mjs .

audit-all: audit deny audit-npm

install-ui:
	cd $(ROOT)/install && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		npm run build

install-dev:
	@raw="$${RUSTASHOP_API_PROXY:-$${RUSTASHOP_BIND:-$(API_BIND)}}"; \
	case "$$raw" in \
		http://*|https://*) API_PROXY="$${raw%/}" ;; \
		*) API_PROXY="http://$${raw%/}" ;; \
	esac; \
	cd $(ROOT)/install && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		RUSTASHOP_API_PROXY="$$API_PROXY" npm run dev

install-cli:
	cd $(ROOT) && $(CARGO) run -p rustashop-api --bin rustashop-install --

## rustdoc → `docs/api-rust/` (GitHub Pages publish folder).
DOC_OUT ?= $(ROOT)/target/doc
DOC_CRATE ?= rustashop

doc:
	cd $(ROOT) && RUSTDOCFLAGS="$(RUSTDOCFLAGS)" $(CARGO) doc --workspace --no-deps
	@test -d "$(DOC_OUT)" || (echo "missing $(DOC_OUT)"; exit 1)
	@rm -rf $(ROOT)/docs/api-rust
	@mkdir -p $(ROOT)/docs/api-rust
	@cp -a "$(DOC_OUT)/." $(ROOT)/docs/api-rust/
	@printf '%s\n' \
		'<!DOCTYPE html>' \
		'<html lang="en">' \
		'<head>' \
		'<meta charset="utf-8">' \
		'<meta http-equiv="refresh" content="0; url=$(DOC_CRATE)/index.html">' \
		'<title>rustashop - Rust API docs</title>' \
		'<link rel="canonical" href="$(DOC_CRATE)/index.html">' \
		'<script>location.replace("$(DOC_CRATE)/index.html");</script>' \
		'</head>' \
		'<body><p><a href="$(DOC_CRATE)/index.html">rustashop API documentation</a></p></body>' \
		'</html>' \
		> $(ROOT)/docs/api-rust/index.html
	@touch $(ROOT)/docs/api-rust/.nojekyll
	@printf '%s\n' \
		'# Rust API documentation (rustdoc)' \
		'' \
		'Open [`$(DOC_CRATE)/index.html`]($(DOC_CRATE)/index.html) (root [`index.html`](index.html) redirects there).' \
		> $(ROOT)/docs/api-rust/README.md
	@echo "docs/api-rust/ updated - open docs/api-rust/index.html"

doc-open: doc
	@xdg-open $(ROOT)/docs/api-rust/index.html 2>/dev/null \
		|| open $(ROOT)/docs/api-rust/index.html 2>/dev/null \
		|| echo "Open docs/api-rust/index.html in a browser"

doc-clean:
	rm -rf $(ROOT)/docs/api-rust
	mkdir -p $(ROOT)/docs/api-rust
	@printf '%s\n' \
		'# Rust API documentation (rustdoc)' \
		'' \
		'Generated by `make doc`. Open [`index.html`](index.html) after building.' \
		> $(ROOT)/docs/api-rust/README.md

openapi:
	cd $(ROOT) && $(CARGO) run -p rustashop-api --bin rustashop-openapi -- $(OPENAPI_OUT)

## Regenerate OpenAPI into a temp file and fail if it differs from the committed dump.
openapi-check:
	@tmpdir=$$(mktemp -d) && \
	trap 'rm -rf "$$tmpdir"' EXIT && \
	cd $(ROOT) && $(CARGO) run -p rustashop-api --bin rustashop-openapi -- "$$tmpdir/openapi.json" && \
	if ! diff -u $(OPENAPI_OUT) "$$tmpdir/openapi.json"; then \
		echo "OpenAPI dump drifted. Run \`make openapi\` and commit $(OPENAPI_OUT)."; \
		exit 1; \
	fi && \
	echo "OpenAPI dump matches utoipa ($(OPENAPI_OUT))."

shop-angular:
	@if ss -tln | grep -qE ':$(SHOP_ANGULAR_PORT)\\b'; then \
		printf '\033[1;31m✗\033[0m  port \033[1m$(SHOP_ANGULAR_PORT)\033[0m busy - stop the other process or set SHOP_ANGULAR_PORT=\n'; \
		exit 1; \
	fi
	@raw="$${RUSTASHOP_API_PROXY:-$(API_BIND)}"; \
	case "$$raw" in \
		http://*|https://*) API_PROXY="$${raw%/}" ;; \
		*) API_PROXY="http://$${raw%/}" ;; \
	esac; \
	BASE_HREF=$${RUSTASHOP_BASE_HREF:-/}; \
	case "$$BASE_HREF" in /|*/) ;; *) BASE_HREF="$$BASE_HREF/";; esac; \
	if curl -sf "$${API_PROXY}/healthz" >/dev/null; then \
		API_STATE=ready; API_COLOR='\033[32m'; \
	else \
		API_STATE=down; API_COLOR='\033[33m'; \
	fi; \
	printf '\n'; \
	printf '  🦀 \033[97m\033[1mrusta\033[0m\033[38;2;235;65;1m\033[1mshop\033[0m 🛒\n'; \
	printf '  \033[2m─────────────────────────────────────\033[0m\n'; \
	printf '  \033[37mapp\033[0m    shop-angular\n'; \
	printf '  \033[37mshop\033[0m   http://127.0.0.1:$(SHOP_ANGULAR_PORT)/\n'; \
	printf '  \033[37mapi\033[0m    %s  %b%s\033[0m\n' "$$API_PROXY" "$$API_COLOR" "$$API_STATE"; \
	printf '  \033[37mbase\033[0m   %s\n' "$$BASE_HREF"; \
	printf '\n'; \
	if [ "$$API_STATE" = down ]; then \
		printf '  \033[38;2;235;65;1m!\033[0m  API not reachable - \033[1mmake run-api\033[0m (or RUSTASHOP_API_PROXY=…)\n\n'; \
	fi; \
	cd $(ROOT)/$(SHOP_ANGULAR_DIR) && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		npm run generate:api && \
		SERVE_EXTRA=; \
		if [ "$$BASE_HREF" != "/" ]; then SERVE_EXTRA="--serve-path $$BASE_HREF"; fi; \
		printf '  \033[2mstarting ng serve…\033[0m\n\n'; \
		RUSTASHOP_API_PROXY="$$API_PROXY" npm start -- --port $(SHOP_ANGULAR_PORT) $$SERVE_EXTRA

admin-angular:
	@if ss -tln | grep -qE ':$(ADMIN_ANGULAR_PORT)\\b'; then \
		printf '\033[1;31m✗\033[0m  port \033[1m$(ADMIN_ANGULAR_PORT)\033[0m busy - stop the other process or set ADMIN_ANGULAR_PORT=\n'; \
		exit 1; \
	fi
	@raw="$${RUSTASHOP_API_PROXY:-$(API_BIND)}"; \
	case "$$raw" in \
		http://*|https://*) API_PROXY="$${raw%/}" ;; \
		*) API_PROXY="http://$${raw%/}" ;; \
	esac; \
	if curl -sf "$${API_PROXY}/healthz" >/dev/null; then \
		API_STATE=ready; API_COLOR='\033[32m'; \
	else \
		API_STATE=down; API_COLOR='\033[33m'; \
	fi; \
	printf '\n'; \
	printf '  🦀 \033[97m\033[1mrusta\033[0m\033[38;2;235;65;1m\033[1mshop\033[0m admin\n'; \
	printf '  \033[2m─────────────────────────────────────\033[0m\n'; \
	printf '  \033[37mapp\033[0m    admin-angular\n'; \
	printf '  \033[37madmin\033[0m  http://127.0.0.1:$(ADMIN_ANGULAR_PORT)/\n'; \
	printf '  \033[37mapi\033[0m    %s  %b%s\033[0m\n' "$$API_PROXY" "$$API_COLOR" "$$API_STATE"; \
	printf '\n'; \
	if [ "$$API_STATE" = down ]; then \
		printf '  \033[38;2;235;65;1m!\033[0m  API not reachable - \033[1mmake run-api\033[0m (or RUSTASHOP_API_PROXY=…)\n\n'; \
	fi; \
	cd $(ROOT)/$(ADMIN_ANGULAR_DIR) && \
		if [ "$(FORCE)" = "1" ] || [ ! -d node_modules ]; then npm ci; fi && \
		printf '  \033[2mstarting ng serve…\033[0m\n\n'; \
		RUSTASHOP_API_PROXY="$$API_PROXY" npm start -- --port $(ADMIN_ANGULAR_PORT)

shop-serenade:
	@if ss -tlnp 2>/dev/null | grep -q ':$(SHOP_SERENADE_PORT) '; then \
		echo "Port $(SHOP_SERENADE_PORT) already in use - reuse that server or set SHOP_SERENADE_PORT"; \
		exit 1; \
	fi
	@test -x $(TRUNK_BIN) || { echo "trunk not found at $(TRUNK_BIN) (install: cargo install trunk)"; exit 1; }
	cd $(ROOT)/$(SHOP_SERENADE_DIR) && env -u NO_COLOR $(TRUNK) serve --release --port $(SHOP_SERENADE_PORT) --address $(SHOP_SERENADE_ADDR)

## Trunk release + build-time SSG HTML into dist/ (API on RUSTASHOP_API_BASE; not a listen process).
shop-ssg:
	@test -x $(TRUNK_BIN) || { echo "trunk not found at $(TRUNK_BIN) (install: cargo install trunk)"; exit 1; }
	cd $(ROOT)/$(SHOP_SERENADE_DIR) && env -u NO_COLOR $(TRUNK) build --release
	cd $(ROOT)/$(SHOP_SSG_DIR) && \
		SERENADE_STATIC_OUTPUT_DIR="$(ROOT)/$(SHOP_SERENADE_DIR)/dist" \
		SERENADE_TRUNK_ASSET_MANIFEST="$(ROOT)/$(SHOP_SERENADE_DIR)/dist/trunk-assets.json" \
		RUSTASHOP_API_BASE="$${RUSTASHOP_API_BASE:-http://$(API_BIND)}" \
		$(CARGO) run --release

admin-serenade:
	@if ss -tlnp 2>/dev/null | grep -q ':$(ADMIN_SERENADE_PORT) '; then \
		echo "Port $(ADMIN_SERENADE_PORT) already in use - reuse that server or set ADMIN_SERENADE_PORT"; \
		exit 1; \
	fi
	@test -x $(TRUNK_BIN) || { echo "trunk not found at $(TRUNK_BIN) (install: cargo install trunk)"; exit 1; }
	cd $(ROOT)/$(ADMIN_SERENADE_DIR) && env -u NO_COLOR $(TRUNK) serve --release --port $(ADMIN_SERENADE_PORT) --address $(ADMIN_SERENADE_ADDR)

## Trunk + debug Tauri window (`cargo tauri dev`).
admin-tauri:
	@test -x $(TRUNK_BIN) || { echo "trunk not found at $(TRUNK_BIN) (install: cargo install trunk)"; exit 1; }
	@command -v cargo-tauri >/dev/null 2>&1 || { echo "cargo-tauri not found (install: cargo install tauri-cli)"; exit 1; }
	cd $(ROOT)/$(ADMIN_TAURI_DIR) && $(CARGO) tauri dev

## Trunk release + release admin Tauri binary (does not open a window).
build-admin-tauri:
	@test -x $(TRUNK_BIN) || { echo "trunk not found at $(TRUNK_BIN) (install: cargo install trunk)"; exit 1; }
	@command -v cargo-tauri >/dev/null 2>&1 || { echo "cargo-tauri not found (install: cargo install tauri-cli)"; exit 1; }
	cd $(ROOT)/$(ADMIN_SERENADE_DIR) && env -u NO_COLOR $(TRUNK) build --release
	cd $(ROOT)/$(ADMIN_TAURI_DIR) && $(CARGO) build --release

## Trunk + debug shop Tauri window (`cargo tauri dev`).
shop-tauri:
	@test -x $(TRUNK_BIN) || { echo "trunk not found at $(TRUNK_BIN) (install: cargo install trunk)"; exit 1; }
	@command -v cargo-tauri >/dev/null 2>&1 || { echo "cargo-tauri not found (install: cargo install tauri-cli)"; exit 1; }
	cd $(ROOT)/$(SHOP_TAURI_DIR) && $(CARGO) tauri dev

## Trunk release + release shop Tauri binary (does not open a window).
build-shop-tauri:
	@test -x $(TRUNK_BIN) || { echo "trunk not found at $(TRUNK_BIN) (install: cargo install trunk)"; exit 1; }
	@command -v cargo-tauri >/dev/null 2>&1 || { echo "cargo-tauri not found (install: cargo install tauri-cli)"; exit 1; }
	cd $(ROOT)/$(SHOP_SERENADE_DIR) && env -u NO_COLOR $(TRUNK) build --release
	cd $(ROOT)/$(SHOP_TAURI_DIR) && $(CARGO) build --release

## GPUI ops / logistics desktop (needs API + RUSTASHOP_ADMIN_API_TOKEN).
ops-gpui:
	cd $(ROOT)/$(OPS_GPUI_DIR) && $(CARGO) run --bin rustashop-ops-gpui

## GPUI POS desktop (needs API; journal under RUSTASHOP_POS_JOURNAL).
pos-gpui:
	cd $(ROOT)/$(POS_GPUI_DIR) && $(CARGO) run --bin rustashop-pos-gpui

run-api:
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) RUSTASHOP_BIND=$${RUSTASHOP_BIND:-$(API_BIND)} $(CARGO) run -p rustashop-api --bin rustashop-api

## API + Universal Serenade FO (HTML on / + Trunk assets). Build shop wasm first: `(cd shops/serenade && trunk build --release)`.
run-api-universal:
	@if ss -tlnp 2>/dev/null | grep -q ':8080 '; then \
		echo "Port 8080 already in use - reuse that API or free it"; \
		exit 1; \
	fi
	@test -f $(ROOT)/$(SHOP_SERENADE_DIR)/dist/trunk-assets.json || { \
		echo "missing $(SHOP_SERENADE_DIR)/dist (run: cd $(SHOP_SERENADE_DIR) && trunk build --release)"; \
		exit 1; \
	}
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) \
		RUSTASHOP_BIND=$${RUSTASHOP_BIND:-$(API_BIND)} \
		RUSTASHOP_SHOP_MODE=universal \
		SERENADE_TRUNK_DIST_DIR="$(ROOT)/$(SHOP_SERENADE_DIR)/dist" \
		$(CARGO) run -p rustashop-api --bin rustashop-api --features shop-universal

run-mcp:
	cd $(ROOT) && RUSTASHOP_API_BASE=$${RUSTASHOP_API_BASE:-http://$(API_BIND)} \
		$(CARGO) run -p rustashop-mcp --bin rustashop-mcp

run-mcp-http:
	@addr="$${RUSTASHOP_MCP_ADDR:-$(MCP_ADDR)}"; \
	port="$${addr##*:}"; \
	if ss -tlnp 2>/dev/null | grep -q ":$${port} "; then \
		echo "Port $${port} already in use - reuse that MCP server or set RUSTASHOP_MCP_ADDR"; \
		exit 1; \
	fi; \
	cd $(ROOT) && RUSTASHOP_API_BASE=$${RUSTASHOP_API_BASE:-http://$(API_BIND)} \
		$(CARGO) run -p rustashop-mcp --bin rustashop-mcp -- --http --listen "$${RUSTASHOP_MCP_ADDR:-$(MCP_ADDR)}"

console:
	cd $(ROOT) && $(CARGO) run -p rustashop-worker --bin rustashop-console -- $(ARGS)

worker:
	cd $(ROOT) && $(CARGO) run -p rustashop-worker --bin rustashop-console -- messenger:consume $(ARGS)

stack-up:
	cd $(ROOT) && $(COMPOSE) up --build -d

docker-build:
	cd $(ROOT) && DOCKER_BUILDKIT=$(DOCKER_BUILDKIT) docker build \
		--network=host \
		-t $(HUB_IMAGE):$(TAG) \
		-t $(HUB_IMAGE):$(APP_VERSION) \
		-f $(DOCKERFILE) \
		.

docker-build-no-cache:
	cd $(ROOT) && DOCKER_BUILDKIT=$(DOCKER_BUILDKIT) docker build \
		--no-cache \
		--network=host \
		-t $(HUB_IMAGE):$(TAG) \
		-t $(HUB_IMAGE):$(APP_VERSION) \
		-f $(DOCKERFILE) \
		.

docker-build-dev:
	cd $(ROOT) && DOCKER_BUILDKIT=$(DOCKER_BUILDKIT) docker build \
		--network=host \
		-t rustashop:dev \
		-t $(HUB_IMAGE):dev \
		-t $(GHCR_PERSONAL_IMAGE):dev \
		-t $(GHCR_WORKER_IMAGE):dev \
		-t $(GHCR_ORG_IMAGE):dev \
		-f $(DOCKERFILE) \
		.

docker-push-dev-hub:
	docker push $(HUB_IMAGE):dev

docker-push-dev-ghcr-personal:
	docker push $(GHCR_PERSONAL_IMAGE):dev

docker-push-dev-ghcr-itc:
	docker push $(GHCR_WORKER_IMAGE):dev
	docker push $(GHCR_ORG_IMAGE):dev

docker-push-dev:
	@if [ "$(CI)" = "1" ]; then \
		echo "Use docker-push-dev-hub / docker-push-dev-ghcr-personal / docker-push-dev-ghcr-itc in CI"; \
		exit 1; \
	fi
	@echo "Logging in to Docker Hub..."; \
	docker login || { echo "Docker Hub login failed"; exit 1; }
	$(MAKE) docker-push-dev-hub
	@echo "Logging in to GHCR (personal)..."; \
	docker login ghcr.io || { echo "Skipping personal GHCR"; exit 0; }
	$(MAKE) docker-push-dev-ghcr-personal
	@echo "Logging in to GHCR (Interchouette / ITC)..."; \
	docker login ghcr.io || { echo "Skipping ITC GHCR"; exit 0; }
	$(MAKE) docker-push-dev-ghcr-itc

docker-push-release-hub:
	docker push $(HUB_IMAGE):$(APP_VERSION)
	docker push $(HUB_IMAGE):latest

docker-push-release-ghcr-personal:
	docker tag $(HUB_IMAGE):$(APP_VERSION) $(GHCR_PERSONAL_IMAGE):$(APP_VERSION)
	docker tag $(HUB_IMAGE):latest $(GHCR_PERSONAL_IMAGE):latest
	docker push $(GHCR_PERSONAL_IMAGE):$(APP_VERSION)
	docker push $(GHCR_PERSONAL_IMAGE):latest

docker-push-release-ghcr-itc:
	docker tag $(HUB_IMAGE):$(APP_VERSION) $(GHCR_WORKER_IMAGE):$(APP_VERSION)
	docker tag $(HUB_IMAGE):latest $(GHCR_WORKER_IMAGE):latest
	docker tag $(HUB_IMAGE):$(APP_VERSION) $(GHCR_ORG_IMAGE):$(APP_VERSION)
	docker tag $(HUB_IMAGE):latest $(GHCR_ORG_IMAGE):latest
	docker push $(GHCR_WORKER_IMAGE):$(APP_VERSION)
	docker push $(GHCR_WORKER_IMAGE):latest
	docker push $(GHCR_ORG_IMAGE):$(APP_VERSION)
	docker push $(GHCR_ORG_IMAGE):latest

docker-push-release: docker-push-release-hub docker-push-release-ghcr-personal docker-push-release-ghcr-itc

db-up:
	cd $(ROOT) && $(COMPOSE) up -d postgres
	@$(MAKE) db-wait

db-down:
	cd $(ROOT) && $(COMPOSE) down

db-wait:
	@cd $(ROOT) && $(COMPOSE) exec -T postgres sh -c 'until pg_isready -U rustashop -d rustashop; do sleep 1; done'

db-psql:
	cd $(ROOT) && $(COMPOSE) exec postgres psql -U rustashop -d rustashop

db-migrate:
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) $(CARGO) run -p rustashop-persist-sqlx --bin rustashop-migrate

db-migrate-seaorm:
	cd $(ROOT) && DATABASE_URL=$(DATABASE_URL) $(CARGO) run -p rustashop-persist-seaorm --bin rustashop-seaorm-migrate

db-seed:
	@echo "Seeding catalog (idempotent; does not wipe the database)"
	@echo "Expect INSERT 0 0 / UPDATE N on re-run when rows already exist."
	cd $(ROOT) && $(COMPOSE) exec -T postgres psql -U rustashop -d rustashop < db/seeds/catalog.sql

# Destroys ALL tables and data in the rustashop database, then re-migrates.
# Refuses unless CONFIRM=YES (example: CONFIRM=YES make db-reset).
db-reset:
	@if [ "$(CONFIRM)" != "YES" ]; then \
		echo ""; \
		echo "REFUSING: make db-reset DROPS SCHEMA public CASCADE."; \
		echo "That deletes every table and all data in database 'rustashop'."; \
		echo "This is not undoable from Make."; \
		echo ""; \
		echo "If you really want that, run:"; \
		echo "  CONFIRM=YES make db-reset"; \
		echo ""; \
		exit 1; \
	fi
	@echo "CONFIRM=YES: dropping schema public and re-running migrations..."
	cd $(ROOT) && $(COMPOSE) exec -T postgres psql -U rustashop -d rustashop -c 'DROP SCHEMA public CASCADE; CREATE SCHEMA public;'
	@$(MAKE) db-migrate

clean:
	cd $(ROOT) && $(CARGO) clean
