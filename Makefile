SHELL := /usr/bin/env bash
.DEFAULT_GOAL := help
.PHONY: help dev build stress test release-bump unreleased-to-fragment bench-gates bench-replay run-costs bench-transcript-search check lint fmt clean types types-check support-table demo-daemon demo-daemon-stop demo-daemon-resync example-extension readme-media readme-media-publish readme-media-export readme-media-import install update service-install service-status service-restart service-logs

PORT := 6172
VITE_PORT := 5174
SANDBOX := /tmp/pdo-dev-sandbox
# The one file carrying the generated harness support table (#855).
SUPPORT_TABLE := docs/reference/harnesses.md
# The README media tool (#856, ADR-0074). `node:sqlite` is still flagged
# experimental: its warning is noise here.
README_MEDIA := node --disable-warning=ExperimentalWarning scripts/readme-media/readme-media.mjs
# The media config (scripts/readme-media/lib/config.mjs): the core's own
# (scripts/readme-media/readme-media.config.mjs) unless CONFIG names another
# repo's — an absolute path, or relative to this checkout.
README_MEDIA_CONFIG = $(if $(CONFIG),--config "$(CONFIG)")
# The TypeScript generated from the daemon's DTOs by ts-rs (#915). Never edit it
# by hand: `make types` rewrites it, `make check` fails when it drifts.
GENERATED_TS := frontend/src/shared/generated
TS_CHECK_DIR := $(CURDIR)/target/ts-rs-check
# Each `#[ts(export)]` type owns one `export_bindings_*` test that writes its file.
# PDO_SKIP_FRONTEND_BUILD: the crate's build.rs typechecks the frontend, which
# imports these very files — generating them must not depend on them. build.rs
# then embeds whatever frontend its OUT_DIR already holds (an empty folder on a
# fresh target/), which is enough for a test build.
EXPORT_TS := PDO_SKIP_FRONTEND_BUILD=1 cargo test --quiet --workspace --lib export_bindings_ -- --test-threads=1

# sccache (ADR draft « les contrôles structurels tournent dans un crate tidy »):
# every PDO worktree starts with an empty target/, and sccache, which lives
# outside of it, hands the compiled dependencies from one worktree to the next.
# Used when installed, unless the caller set RUSTC_WRAPPER itself; without it,
# the build works the same, only slower, and says how to get it.
ifeq ($(origin RUSTC_WRAPPER),undefined)
ifneq ($(shell command -v sccache 2>/dev/null),)
export RUSTC_WRAPPER := sccache
else
$(info warning: sccache is not installed, so every fresh worktree compiles the dependencies again. Install it with `cargo install sccache --locked`.)
endif
endif

# ---- installed global daemon (build-from-source; runs as a systemd --user service) ----
REPO_URL      := git@github.com:Loulen/prompt-driven-orchestrator.git
PDO_PROD_DIR  ?= $(HOME)/.pdo/app
PDO_PROD_PORT ?= 6160
PDO_BIN       ?= $(HOME)/.local/bin/pdo

help:
	@echo "Targets:"
	@echo "  make dev     Run dev daemon (port $(PORT)) + Vite (port $(VITE_PORT)) for chrome-MCP testing"
	@echo "  make build   cargo build (build.rs runs pnpm run build, frontend embedded into daemon)"
	@echo "  make test [SCOPE=UNIT|INTEGRATION|FULL] [BASE=<ref>] [DRY_RUN=1] [FRESH=1]  The checks of the diff since the Run's source branch, cheapest first, stopping at the first failure; durations per step at the end"
	@echo "              memory: UNIT reruns what failed or changed since its last pass; INTEGRATION/FULL answer at once on a SHA already green (clean tree); FRESH=1 forgets it"
	@echo "              UNIT (default): fmt, structural checks, front typecheck/lint, the touched crates' tests, vitest related, the touched scripts' tests"
	@echo "              INTEGRATION: UNIT + cargo check, clippy, types-check, the tests of the touched crates and their dependents, doctests"
	@echo "              FULL [E2E_PORT=5273]: every step of .github/workflows/ci.yml, E2E included, + the scripts' tests (the CI of the PR to main runs it)"
	@echo "  make stress FILTER='<filterset>' [RUNS=3] [LOAD=<n>] [THREADS=<n>]  Run the tests FILTER selects RUNS times on a loaded CPU; how many runs each failed in"
	@echo "  make release-bump [DRY_RUN=1]  What the CI of main runs: the highest level of changelog.d/, versions bumped, CHANGELOG entry assembled, draft ADRs numbered, one commit"
	@echo "  make unreleased-to-fragment NAME=<ticket>-<slug> LEVEL=patch|minor|major [API_LEVEL=…]  Move a former ## Unreleased entry of the CHANGELOG into changelog.d/<NAME>.md"
	@echo "  make bench-gates REF=\"<ref> [<ref> …]\" [PAIRS=default]  Measure the dev loop (or each diff at every verification level) at each ref in a throwaway worktree; one markdown table"
	@echo "  make bench-replay RUN=<run-id>  A real Run replayed: its make scoped passes then against UNIT now, per iteration"
	@echo "  make run-costs RUN=<run-id> [URL=…]  Cost and duration per ticket of a Run and its child Runs (read only)"
	@echo "  make bench-transcript-search [RELEASE=1]  Bench 15 concurrent searches over a Run's transcripts"
	@echo "  make check   cargo check + generated TS types current + tsc --noEmit + the harness support table (docs/reference/harnesses.md) is current"
	@echo "  make types   Regenerate the TS types of the daemon's DTOs into $(GENERATED_TS)"
	@echo "  make lint    cargo clippy + eslint"
	@echo "  make fmt     cargo fmt"
	@echo "  make clean   cargo clean (embedded frontend included) + rm a stray frontend/dist"
	@echo "  make demo-daemon PORT=<p> [TEST_EXT=1] [DEFAULT_SOURCES=1] [BIND=0.0.0.0]  Start a demo daemon for an agentic test: this branch's pdo, fresh HOME under /tmp/pdo-demo-<p>; no default Source unless DEFAULT_SOURCES=1"
	@echo "  make demo-daemon-stop PORT=<p>          Stop it: its pid and its tmux socket pdo-<p>, nothing else"
	@echo "  make example-extension DIR=<dir>        Build the test extension as an installed extension into <dir>/extension, ready for 'pdo ext install --file <dir>'"
	@echo "  make demo-daemon-resync PORT=<p>        Copy the host's harness logins into its HOME again (« Login expired »)"
	@echo "  make support-table  Regenerate the harness support table in docs/reference/harnesses.md from the code"
	@echo "  make readme-media [SCENE=stats]   Record the README media (2 variants per scene) into .readme-media/ — see scripts/readme-media/README.md"
	@echo "  make readme-media-publish [SCENE=…]  Copy the selected variants into docs/assets/readme/"
	@echo "    … CONFIG=<file>             Same, for another repo's media config (its binary, scenes, selection, destination)"
	@echo "  make readme-media-export   Copy the README target pipelines into your library as readme-* (to redraw them)"
	@echo "  make readme-media-import   Bring your readme-* pipelines back into scripts/readme-media/fixture/targets/"
	@echo ""
	@echo "Installed global daemon ($(PDO_PROD_DIR), port $(PDO_PROD_PORT)):"
	@echo "  make install          Clone if needed + build release + install $(PDO_BIN)"
	@echo "  make service-install  Generate+enable systemd --user unit + linger (starts at boot)"
	@echo "  make update           Pull latest main + rebuild + swap binary + restart service"
	@echo "  make service-status   systemctl --user status pdo"
	@echo "  make service-restart  systemctl --user restart pdo"
	@echo "  make service-logs     journalctl --user -u pdo -f"

# No `--` before `--port`: npm swallowed it, pnpm forwards it verbatim to the
# script, and `vite -- --port 5174` silently falls back to vite's own 5173.
dev:
	@mkdir -p $(SANDBOX)
	@cargo build
	@trap 'kill 0' EXIT INT TERM; \
	  (cd $(SANDBOX) && PDO_PORT=$(PORT) $(CURDIR)/target/debug/pdo daemon) & \
	  (cd frontend && PDO_PORT=$(PORT) pnpm run dev --port $(VITE_PORT)) & \
	  wait

# build.rs runs `pnpm run build` itself, into target/ (#21): a `pnpm run build`
# here would only write a frontend/dist nothing embeds.
build:
	cargo build

# Les `PDO_*` et `GIT_*` de l'environnement appelant, retirés des tests : lancée depuis une
# session de node PDO, la suite héritait de `PDO_UPDATE_CHECK=0`, `PDO_RUN_ID`,
# `PDO_DAEMON_URL`… et ses daemons de test les lisaient (check de mise à jour coupé,
# release_channel rouge). Un test qui veut une variable la pose lui-même. Les
# réglages du build (`PDO_FRONTEND_DIST`, `PDO_SKIP_FRONTEND_BUILD`) restent ;
# `make test SCOPE=FULL` retire lui-même `PDO_SKIP_FRONTEND_BUILD`
# (scripts/gates/lib/env.mjs) : son smoke vérifie l'UI construite.
# Les `GIT_*` partent tous aussi : un node reçoit de son hôte une configuration et des
# identifiants git, et `GIT_CONFIG_GLOBAL` remplace le `~/.gitconfig` qu'un test écrit
# dans son propre HOME (les refus de clone simulés n'étaient plus lus).
# Défense en profondeur : le binaire `it` et le daemon e2e retirent eux-mêmes les
# mêmes variables (crates/pdo/tests/common/host_env.rs, frontend/e2e/e2e-home.ts).
NO_NODE_ENV := env $(foreach v,$(filter-out PDO_FRONTEND_DIST PDO_SKIP_FRONTEND_BUILD,$(filter PDO_% GIT_%,$(.VARIABLES))),-u $(v))

# The tests FILTER selects (nextest's -E), RUNS times, each run beside LOAD busy
# loops on the CPU: a test that passes alone and fails under load shows before
# it reaches a merge. Prints how many runs each test failed or leaked in. scripts/stress/.
stress:
	@FILTER='$(FILTER)' RUNS=$(RUNS) LOAD=$(LOAD) THREADS=$(THREADS) $(NO_NODE_ENV) node scripts/stress/stress.mjs

# The one verification command (ADR draft « trois niveaux de vérification »):
# SCOPE=UNIT (default) while implementing, SCOPE=INTEGRATION once per ticket on its
# final SHA, SCOPE=FULL once per story (the CI of the PR to `main`). The plan comes
# from the diff since the merge-base with BASE=, else the branch the Run started from
# (PDO_SOURCE_BRANCH, handed in as TEST_SOURCE_BRANCH since NO_NODE_ENV strips it),
# else the nearest local branch; printed first (DRY_RUN=1: the plan only). Steps run
# from the cheapest to the most expensive and stop at the first failure; nextest
# keeps --no-fail-fast inside its step. A doc-only delta stops after the structural
# checks. scripts/gates/lib/plan.mjs, tested by `node --test`.
# Memory (scripts/gates/lib/memory.mjs, in target/make-test/): UNIT reruns the steps
# that failed or that the delta since its last pass touches; INTEGRATION and FULL
# answer "already green" on a SHA green at that level or above (clean tree, same
# toolchain). FRESH=1: a complete pass.
# nextest ne lance pas les doctests : INTEGRATION et FULL ont leur étape `--doc`.
# E2E_PORT: the port of FULL's E2E daemon (5273 by default).
test:
	@SCOPE='$(SCOPE)' BASE='$(BASE)' DRY_RUN='$(DRY_RUN)' FRESH='$(FRESH)' TEST_SOURCE_BRANCH='$(PDO_SOURCE_BRANCH)' \
	  $(NO_NODE_ENV) $(if $(E2E_PORT),PDO_E2E_PORT=$(E2E_PORT)) node scripts/gates/test.mjs

# Run by the CI of `main` (release-on-main.yml), never on a ticket (ADR-0095):
# takes the highest level of the fragments of changelog.d/, bumps the workspace,
# the extension API, the front's shared module and Cargo.lock, assembles the
# fragments into the version's CHANGELOG entry and deletes them, numbers the
# draft ADRs, then commits `chore(release)`. DRY_RUN=1 prints the plan only.
release-bump:
	DRY_RUN=$(DRY_RUN) node scripts/release/release-bump.mjs

# A `## Unreleased` entry written under the former model becomes a fragment.
unreleased-to-fragment:
	NAME=$(NAME) LEVEL=$(LEVEL) API_LEVEL=$(API_LEVEL) node scripts/release/unreleased-to-fragment.mjs

# The dev loop measured before/after: for each
# ref of REF, a throwaway worktree (removed even on failure), then the cold build,
# the build with a warm sccache, the time to the first structural failure, the
# narrow check of a front-only diff (`make scoped`, or UNIT at a ref with
# `make test SCOPE=`) and the full suite; a check the ref lacks is
# « n/a ». Needs ~25 GB free per cold build (MIN_FREE_GB=). OUT= names the table.
# PAIRS="<base>..<head>[..<fix>] | <file.patch> | <dir> …" (PAIRS=default: the four
# diffs of scripts/bench/diffs/): each diff applied on each ref of REF, after the
# same warm-up, and measured at every level the ref has: `make scoped` then
# `make gate` twice before the levels; UNIT, INTEGRATION, then FULL twice after.
bench-gates:
	@REF='$(REF)' PAIRS='$(PAIRS)' OUT='$(OUT)' MIN_FREE_GB='$(MIN_FREE_GB)' node scripts/bench/bench-gates.mjs

# A real Run replayed: per implementer iteration, the time of its `make scoped`
# passes then (its transcript, on the daemon of URL=, else PDO_DAEMON_URL) against
# one UNIT pass now on the same diff, then INTEGRATION once on the final SHA, in a
# throwaway worktree. NODE= picks the implementer, DRY_RUN=1 reads the passes only.
bench-replay:
	@RUN='$(RUN)' URL='$(URL)' NODE='$(NODE)' DRY_RUN='$(DRY_RUN)' OUT='$(OUT)' MIN_FREE_GB='$(MIN_FREE_GB)' node scripts/bench/bench-replay.mjs

# The cost and duration per ticket of a story: a Run and its child Runs, read on
# the daemon of URL= (else PDO_DAEMON_URL, PDO_TOKEN as the bearer). Read only.
run-costs:
	@RUN='$(RUN)' URL='$(URL)' OUT='$(OUT)' node scripts/bench/run-costs.mjs

# The bench of the search over a Run's transcripts (CORE-82): 15 searches at once
# on a realistic Run, against the list of the Runs and the opening of a node.
# Ignored by `make test`'s nextest (`#[ignore]`); the numbers are printed. RELEASE=1 measures an
# optimized build.
bench-transcript-search:
	$(NO_NODE_ENV) cargo nextest run -p pdo-daemon --test it $(if $(RELEASE),--release) \
	  --run-ignored only --no-capture bench_fifteen_concurrent_searches

check:
	cargo check --workspace
	$(MAKE) --no-print-directory types-check
	cd frontend && pnpm run typecheck
	# The harness support table in docs/reference/harnesses.md is generated from the
	# capability declaration in crates/pdo-harness/src/domain/probes/ (#617). A
	# hand-edited table would be wrong at the next capability; this fails and names
	# the drift instead. Fix it with `make support-table`, never by editing the block.
	cargo run --quiet -p pdo-daemon -- docs support-table --check --file $(CURDIR)/$(SUPPORT_TABLE)

# Regenerate the TS types of every DTO the daemon sends (ts-rs). Run it after
# changing a serialized Rust struct or enum, and commit the result.
types:
	rm -rf $(GENERATED_TS)
	mkdir -p $(GENERATED_TS)
	export TS_RS_EXPORT_DIR=$(CURDIR)/$(GENERATED_TS) && $(EXPORT_TS) > /dev/null

# Fails, and shows the diff, when a DTO changed without `make types`: the front
# would otherwise compile against a contract the daemon no longer speaks.
types-check:
	rm -rf $(TS_CHECK_DIR)
	export TS_RS_EXPORT_DIR=$(TS_CHECK_DIR) && $(EXPORT_TS) > /dev/null
	@diff -r $(TS_CHECK_DIR) $(GENERATED_TS) || { \
	  echo "FAIL: $(GENERATED_TS) is out of date with the Rust DTOs. Run 'make types' and commit the result." >&2; \
	  exit 1; }

# Rewrite the generated block of docs/reference/harnesses.md from the code. Run it
# after adding a harness, adding a capability, or moving a "last validated version".
support-table:
	cargo run --quiet -p pdo-daemon -- docs support-table --write --file $(CURDIR)/$(SUPPORT_TABLE)

# The demo daemon of the agentic tests (docs/agents/run-scenario.md): this
# branch's `pdo daemon` (or, TEST_EXT=1, the test extension's demo daemon) on
# PORT, under a fresh HOME in /tmp/pdo-demo-<PORT>, with no PDO_* nor TMUX*
# inherited. PORT is required: the 6172 of `make dev` is not a default here.
# DEMO_ENV='NAME=value …' sets variables on the daemon explicitly; BIND=0.0.0.0 lets a
# sandboxed Run's containers reach it (loopback by default), BIND_ALL=1 being short for it. The stop
# reaches the pid of the pidfile and the tmux socket pdo-<PORT>, never the
# user's daemon or tmux server; KEEP=1 keeps /tmp/pdo-demo-<PORT> (logs).
DEMO_DAEMON := node --disable-warning=ExperimentalWarning scripts/demo-daemon/demo-daemon.mjs
comma := ,
DEMO_PORT_HINT = $(if $(filter demo-daemon-stop demo-daemon-resync,$@),the port of a running demo daemon,a free port$(comma) 6400 to 6999)
DEMO_PORT = $(if $(filter command line environment,$(origin PORT)),$(PORT),$(error PORT=<port> is required, e.g. make $@ PORT=6491 ($(DEMO_PORT_HINT))))

demo-daemon:
	@$(DEMO_DAEMON) start $(DEMO_PORT) $(if $(filter 1,$(TEST_EXT)),--test-ext) $(if $(filter 1,$(DEFAULT_SOURCES)),--default-sources) $(if $(DEMO_ENV),--env '$(DEMO_ENV)') $(if $(BIND),--bind '$(BIND)',$(if $(filter 1,$(BIND_ALL)),--bind 0.0.0.0))

# The internal test extension as an installable executable (CORE-452): built
# through the extension kit, copied to `<DIR>/extension` (the name the daemon
# looks for), then `pdo ext install --file <DIR>` installs it.
#
# With `EXAMPLE=peer_extension PEER=<id>` (CORE-455) it builds an interop peer of
# that id instead: two peers installed together call each other by name
# (`POST /ext/<id>/call`). The peer's id is baked into the `extension` launcher.
EXAMPLE_NAME = $(or $(EXAMPLE),test_extension)
example-extension:
	@test -n "$(DIR)" || { echo "usage: make example-extension DIR=<dir> [EXAMPLE=peer_extension PEER=<id>]" >&2; exit 2; }
	@test "$(EXAMPLE_NAME)" != peer_extension || test -n "$(PEER)" || { echo "PEER=<id> names the peer" >&2; exit 2; }
	PDO_SKIP_FRONTEND_BUILD=1 cargo build -p pdo-daemon --example $(EXAMPLE_NAME)
	mkdir -p "$(DIR)"
	@if [ "$(EXAMPLE_NAME)" = peer_extension ]; then \
		cp target/debug/examples/peer_extension "$(DIR)/peer-bin"; \
		printf '#!/bin/sh\nPDO_TEST_PEER=%s exec "$$(dirname "$$0")/peer-bin"\n' "$(PEER)" > "$(DIR)/extension"; \
		chmod +x "$(DIR)/extension"; \
	else cp "target/debug/examples/$(EXAMPLE_NAME)" "$(DIR)/extension"; fi
	@echo "Built: pdo ext install --file $(DIR)"

demo-daemon-stop:
	@$(DEMO_DAEMON) stop $(DEMO_PORT) $(if $(filter 1,$(KEEP)),--keep)

# The host refreshed a harness login (claude rotates its token) and the demo's
# nodes read « Login expired »: copy the host's auth into the demo HOME again.
demo-daemon-resync:
	@$(DEMO_DAEMON) resync $(DEMO_PORT)

# README media (ADR-0074): a sealed demo instance, real UI, real agents for the
# live scenes. Costs an agent session per live scene — regenerate only when a
# scene visibly changed. `SCENE=a,b` limits the run; `VARIANT=a` one variant.
# `CONFIG=<file>`: another repo's media config; its binary is its own, so the
# core is not built.
readme-media:
	$(if $(CONFIG),,cargo build)
	SCENE=$(SCENE) VARIANT=$(VARIANT) KEEP_DEMO=$(KEEP_DEMO) $(README_MEDIA) record $(README_MEDIA_CONFIG)

readme-media-publish:
	SCENE=$(SCENE) $(README_MEDIA) publish $(README_MEDIA_CONFIG)

# The target pipelines of the README scenes (ADR-0074 §6), between the fixture
# and your library (~/.pdo/pipelines): export as readme-*, redraw them in the
# editor, import. The export never overwrites a readme-* you modified.
# Core-only: `CONFIG` is passed on so another repo's config is refused.
readme-media-export:
	$(README_MEDIA) export $(README_MEDIA_CONFIG)

readme-media-import:
	$(README_MEDIA) import $(README_MEDIA_CONFIG)

lint:
	cargo clippy --workspace --all-targets -- -D warnings
	cd frontend && pnpm run lint

fmt:
	cargo fmt --all

# The embedded frontend lives under target/ (cargo clean removes it); frontend/dist
# only exists after a manual `pnpm run build` in frontend/.
clean:
	cargo clean
	rm -rf frontend/dist

# ---- installed global daemon ----
# `install` / `update` build the PRODUCTION daemon in $(PDO_PROD_DIR): pnpm must
# be on the PATH of the shell running make (nvm, corepack or a package manager),
# same as node already had to be. `pnpm install --frozen-lockfile` is the `npm ci`
# equivalent: it refuses to touch pnpm-lock.yaml. On the first update after the
# npm -> pnpm switch, the pull brings pnpm-lock.yaml in before the install runs,
# and pnpm relinks the clone's existing node_modules onto its store.

install:
	@test -d $(PDO_PROD_DIR)/.git || git clone $(REPO_URL) $(PDO_PROD_DIR)
	cd $(PDO_PROD_DIR)/frontend && pnpm install --frozen-lockfile
	cd $(PDO_PROD_DIR) && cargo build --release
	install -m755 $(PDO_PROD_DIR)/target/release/pdo $(PDO_BIN)
	@$(PDO_BIN) --version

update:
	cd $(PDO_PROD_DIR) && git fetch origin && git checkout main && git pull --ff-only
	cd $(PDO_PROD_DIR)/frontend && pnpm install --frozen-lockfile
	cd $(PDO_PROD_DIR) && cargo build --release
	install -m755 $(PDO_PROD_DIR)/target/release/pdo $(PDO_BIN)
	systemctl --user restart pdo
	@echo "updated -> $$($(PDO_BIN) --version)"

service-install:
	@mkdir -p $(HOME)/.config/systemd/user
	@printf '[Unit]\nDescription=PDO (Prompt-Driven Orchestrator) daemon\nAfter=network-online.target\nWants=network-online.target\n\n[Service]\nType=simple\nWorkingDirectory=$(PDO_PROD_DIR)\nEnvironment=PDO_PORT=$(PDO_PROD_PORT)\nEnvironment=PATH=$(HOME)/.local/bin:%s:/usr/local/bin:/usr/bin:/bin\nExecStart=$(PDO_BIN) daemon\nRestart=on-failure\nRestartSec=3\nKillMode=process\n\n[Install]\nWantedBy=default.target\n' "$$(dirname $$(command -v node))" > $(HOME)/.config/systemd/user/pdo.service
	systemctl --user daemon-reload
	loginctl enable-linger $(USER)
	systemctl --user enable --now pdo
	@systemctl --user --no-pager status pdo | head -6

service-status:
	systemctl --user --no-pager status pdo

service-restart:
	systemctl --user restart pdo

service-logs:
	journalctl --user -u pdo -f
