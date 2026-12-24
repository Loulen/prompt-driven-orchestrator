# Git flow (this repo)

Project overrides to the `git-flow` skill. **Solo dev — the flow is deliberately relaxed.** Where
this file and the skill disagree, **this file wins**; the skill describes the full team flow.

## What differs from the skill

- **No `develop` branch.** `main` is the only integration target (`origin/HEAD → main`).
- **`integration/<business-ref>-<slug>` merges straight to `main`** — no develop hop.
- **The HP suite is opt-in.** The skill runs `/agentic-tests HP` before an integration→main merge;
  here it runs only on request.
- **The agent may perform the merge.** The skill reserves develop/main merges for a human; solo,
  the agent merges (and reconciles conflicts) directly.
- **`main` is not branch-protected**, but `integration/*` -> `main` goes through a PR: its CI is
  where `make test SCOPE=FULL` runs (see *Verification levels*). The merge waits for it green.

## What still holds

- **Branch shape** stays the skill's: `integration/*`, `feature/*`, `hotfix/*`, off the right base.
- **Verification levels** (ADR draft `trois-niveaux-de-verification`, which replaces the three
  gates of ADR-0094): one command, `make test SCOPE=<level>`, UNIT by default. Each level computes
  its plan from the diff since the merge-base with the branch the Run started from
  (`PDO_SOURCE_BRANCH`; `BASE=<ref>` to change it, else the nearest local branch), prints it, runs
  its steps from the cheapest to the most expensive and **stops at the first that fails** (inside a
  step, the tool lists all its failures: nextest without fail-fast). The log ends on the duration
  of each step. `DRY_RUN=1` prints the plan only. A delta of documentation only (Markdown, `docs/`)
  stops after the structural checks, at any level; a Markdown file a crate embeds (the CHANGELOG,
  `docs/reference/extension-ui.md`) counts as documentation at UNIT, and from INTEGRATION on runs
  the tests of the crate embedding it. A change to `Cargo.toml` or `Cargo.lock` touches every
  crate: even UNIT then tests the whole workspace.

  | Level | Runs | When | Where |
  | --- | --- | --- | --- |
  | `make test` (UNIT) | `cargo fmt --check`, the structural checks of `crates/tidy`, the extension contract check, the front's typecheck and lint, the touched script suites, `vitest related` on the touched front files, nextest on the touched crates alone | after each change, while implementing | the implementer's worktree |
  | `make test SCOPE=INTEGRATION` | UNIT, plus `cargo check`, clippy and `types-check`, nextest on the touched crates and their dependents, their doctests | once per ticket, on its final SHA, before it merges into its `integration/*` | the ticket's tester, beside the FP |
  | `make test SCOPE=FULL` | every step `.github/workflows/ci.yml` declares, E2E included, plus the script tests | once per story, before `integration/*` -> `main` | the CI of the PR to `main` (also runs locally) |

  **`make test` remembers** (state in `target/make-test/` of the worktree, shared by the nodes of a
  Run, ignored by git). UNIT keeps its last pass (the working tree, each step's verdict) and the
  next one reruns the steps that failed or did not run, plus those the delta since that pass
  touches, each whole (`fmt`, the structural checks and the contract check on any delta); a step
  green last time and untouched since is skipped. INTEGRATION and FULL record a green SHA only on
  a clean tree, and answer at once `already green on <sha>` on the same SHA and merge-base with a
  clean tree and the same toolchain (rustc, node); a higher level counts for a lower one. A dirty
  tree, another SHA, base or toolchain runs the pass, and the log's `memory:` line says why. What
  git does not see (`frontend/node_modules`, the pnpm or nextest version) does not reset it:
  `FRESH=1` forces a complete pass.

  What a ticket no longer checks (the crates unrelated to its diff, the vitest files unrelated to
  its front files, the E2E) is caught by FULL before anything reaches `main`.

  **The extension contract** is checked from UNIT on: a diff touching the extension API, the kit,
  the front's shared module or `frontend/public/shared/` raises `CONTRACT_MINOR` (`CONTRACT_MAJOR`
  for a break) in `crates/pdo-extension-api/src/contract.rs`, or one of its commits carries the
  trailer `Contract: unchanged (<why>)`. Otherwise UNIT refuses it and names `CONTRACT_MINOR`.

  A ticket merges into its `integration/*` on a green INTEGRATION, a green FP and no blocking
  finding. HP is on request only.

  On a Runner, as orders of magnitude: UNIT takes a few minutes, INTEGRATION 10 to 30 min, FULL
  30 to 60 min, above the 10-minute cap of a Bash call. Run anything long as below.
- **Running a long check**: in the background, log and exit code to files, one log name per
  level so an INTEGRATION run does not overwrite a UNIT one (`target/` is gitignored):

  ```bash
  # Bash tool with run_in_background: true; never `timeout`, never `| tail`
  mkdir -p target; make test SCOPE=INTEGRATION > target/test-integration.log 2>&1; echo $? > target/test-integration.exit
  # on the end-of-command notification, not before (no sleep, no polling Monitor):
  cat target/test-integration.exit                      # 0 = green, anything else = red
  grep '^GATE:' target/test-integration.log             # GATE: OK | GATE: FAILED <step> | GATE: ERROR <msg>
  sed -n '/^==> Steps/,$p' target/test-integration.log  # per-step durations + failure lines
  ```

  Same for UNIT, with `target/test-unit.log` and `target/test-unit.exit`. **The exit file is the
  verdict**; the `GATE:` line of the log, `GATE: OK` or `GATE: FAILED <step>` (followed by make's
  own `Error` line when red), names the step that failed (`GATE: ERROR <msg>`: the plan could not
  be computed). make exits `2` on both, so only the `GATE:` line tells them apart. Green only from
  an exit file at `0` together with `GATE: OK`, never from a partial read or the tail alone. Never kill a run to rerun it from scratch.
- **A test that fails in `make test` outside the diff and passes alone** is not ignored, nor rerun
  until green: `make stress FILTER='test(/<name>/)' RUNS=3` runs it on a loaded CPU and says in
  how many runs it failed (whole output in `target/stress/`). A test that fails there has a cause
  to fix, usually a wait counted from the wrong moment or a test that blocks its daemon. Two rules
  keep them away:
  - **A test never sleeps its thread while its daemon works.** `TestDaemon` runs on the test's
    tokio runtime, single-threaded by default: `std::thread::sleep` freezes it.
    `tokio::time::sleep(..).await` instead; a sleep that never runs on that runtime (a sync
    `#[test]`, a thread of its own, the setup or the teardown), or blocks it on purpose, says so
    with `// blocking: <why>`. The structural checks of `make test` check it in `crates/pdo/tests/`
    (`crates/tidy/tests/test_runtime.rs`); other blocking waits (a channel's `recv`,
    `Child::wait`) and the tests of the other crates are review's.
  - **A wait is counted from the event it is about**: « within seconds » of the dialog on screen
    (the agent of the test says when it shows it), not of the Run's creation, which includes a
    Runner's start, its clone and the session's launch; « at once » of the stop signal, not of
    the process' start.
  - **A session's script says nothing after `pdo complete`**: the daemon stops the session of a
    completed node as soon as it applies the completion. What must survive it runs out of the
    session (`setsid`), its output in a file.
- **A merge closes no Tâche by itself** (tickets live in `pm`, Backlog `CORE`, no `Closes #N`):
  the node that validates a ticket sets it to `Done` once its merge is **on the remote**; the story
  goes to `Done` at the `integration/*` → `main` merge. Branches are named after the story's ID
  (`integration/CORE-8-<slug>`) and the ticket's ID (`feature/CORE-9-<slug>`).
- **No version bump on a ticket.** A ticket touches no version (workspace, extension API, the
  front's shared module, `Cargo.toml` / `Cargo.lock`), no line of `CHANGELOG.md`, and takes no ADR
  number (ADR-0095).
  It writes a **changelog fragment** of its own, `changelog.d/<ticket>-<slug>.md`: a frontmatter
  with the semver level it asks (`level: patch|minor|major`) and, when it touches the extension API,
  the API's (`api: …`); below, its entry, in English and without ticket ids: what changes on
  screen, the new seams, the breaking changes (format: `changelog.d/README.md`). A new ADR is born
  `docs/adr/draft-<slug>.md`, cited `ADR draft-<slug>`. `crates/tidy/tests/changelog.rs` checks
  the fragments at every level of `make test`: name, level, an entry in English ASCII, no ticket
  id, no issue number, no « » quotes, no ADR draft cited (the release would turn it into an
  `ADR-NNNN`); and that the CHANGELOG has no `## Unreleased` entry. `make release-bump` checks the
  same rules again before it writes, for a fragment that reached `main` without `make test`. Two
  branches never write the same file: they merge without a conflict.
- **A merge that brings a `## Unreleased` entry** (from a branch still on the former model): move
  it into a fragment, `make unreleased-to-fragment NAME=<ticket>-<slug> LEVEL=patch|minor|major`
  (`API_LEVEL=` when it touches the API).
- **Merged `integration/*` branches are throwaway** — delete once merged (skill's *Cleanup*); never
  pile new work onto an already-merged branch.

## `integration/*` -> `main`

The story merges without a bump: the version, the CHANGELOG and the ADR numbers are set by the CI
of `main`, after the merge.

1. Bring the integration branch up to date with `main`, then open the PR to `main`: its CI runs
   `make test SCOPE=FULL`'s steps, the frontend's Playwright suite included, which no ticket
   runs. It must be green. Review the fragments' levels with the PR: they make the version.
   `make release-bump DRY_RUN=1` prints the plan (level, versions, assembled entry, ADR numbers).
2. Merge into `main`. Nothing else: no bump, no `chore(release)` commit on the branch.
3. On the push, `.github/workflows/release-on-main.yml` runs `scripts/release/release-main.mjs`:
   the highest level of the fragments left bumps the workspace, the extension API (the level the
   fragments declare for it, a patch otherwise), the front's shared module and `Cargo.lock`; the
   fragments become the version's entry on top of the CHANGELOG and are deleted; the draft ADRs
   are numbered and their citations rewritten; one commit `chore(release): vX.Y.Z` and its tag go
   to `main` in one push, and the tag publishes (`release.yml`). Its passes are serialized: two
   merges a few minutes apart release in their order. `Run workflow` on it (dry run by default)
   prints the plan and publishes nothing. The release is out for Linux first: the same tag starts
   `release-mac.yml`, which adds the Mac archive once a machine has built it. That run is red when
   GitHub found no machine: `Re-run failed jobs` on it, even after a newer release, is enough.
4. **A story that changes the extension kit** writes the release order of the three repositories
   in its PR (Release section): the core merged and tagged, then `Loulen/pdo-extensions` pins the
   kit on that tag and publishes, then the Distribution. The steps are in
   `docs/reference/extension-release.md` › *Release order, when a story changes the kit*. Never
   squash such a story: the extensions pin a commit of its integration branch until the tag exists.

> Grows past solo? Revert to the skill's full flow (add `develop`, gate integration→main on HP + a
> human merge) and shrink or delete this file.
