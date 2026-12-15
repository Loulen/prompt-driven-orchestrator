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
- **`main` is not branch-protected** — direct push / fast-forward is allowed, so a merge is usually
  `merge into the integration branch → fast-forward main`, no PR required.

## What still holds

- **Branch shape** stays the skill's: `integration/*`, `feature/*`, `hotfix/*`, off the right base.
- **Three gates** (ADR-0094):
  - `make fast` while you work: `cargo fmt --check` and the structural checks of `crates/tidy`, in
    under a minute even on a fresh checkout.
  - `make scoped` after a change: `make fast`, then only what the diff since the merge-base with the
    branch you started from touches (`BASE=` to change it). It prints its plan first: frontend ->
    typecheck, lint, vitest; a crate -> nextest and clippy on it and its dependents; a type
    exported to the front -> `types-check`; doc only -> nothing more.
  - `make gate`, the **gate of a ticket**, once, after the FP and its minor fixes (those go
    through `make scoped` on the delta, replaying only the FP steps they touch): every step
    `.github/workflows/ci.yml` declares except the E2E, without fail-fast (vitest is a CI step), plus
    the script tests. It lists every failure at the end.

  On a Runner, as orders of magnitude: `make fast` under a minute, `make scoped` 10 to 30 min,
  `make gate` 30 to 45 min, above the 10-minute cap of a Bash call. Run the last two as below.

  A ticket merges into its `integration/*` on a green `make gate`, a green FP and no blocking
  finding. The E2E (`make e2e`) runs once per story, before `integration/*` -> `main`. HP is on
  request only.
- **Running a long gate** (`make scoped`, `make gate`): in the background, log and exit code to
  files, one log name per gate so a scoped run does not overwrite a full one (`target/` is
  gitignored):

  ```bash
  # Bash tool with run_in_background: true; never `timeout`, never `| tail`
  mkdir -p target; make gate > target/gate.log 2>&1; echo $? > target/gate.exit
  # on the end-of-command notification, not before (no sleep, no polling Monitor):
  cat target/gate.exit                      # 0 = green, anything else = red
  grep '^GATE:' target/gate.log             # GATE: OK | GATE: FAILED <steps> | GATE: ERROR <msg>
  sed -n '/^==> Steps/,$p' target/gate.log  # per-step table + failure lines
  ```

  Same for `make scoped`, with `target/gate-scoped.log` and `target/gate-scoped.exit`. **The exit
  file is the verdict**; the `GATE:` line of the log, `GATE: OK` or `GATE: FAILED <step>, <step>`
  (followed by make's own `Error` line when red), names the failed steps (`GATE: ERROR <msg>`: the gate could not run its steps). Green only from
  an exit file at `0` together with `GATE: OK`, never from a partial read or the tail alone. A
  non-zero exit with no `GATE:` line means the gate stopped early (in `make scoped`, a red
  `make fast`): read the last lines of the log. Never kill a gate to rerun it from scratch.
- **A test that fails in a gate outside the diff and passes alone** is not ignored, nor rerun
  until green: `make stress FILTER='test(/<name>/)' RUNS=3` runs it on a loaded CPU and says in
  how many runs it failed (whole output in `target/stress/`). A test that fails there has a cause
  to fix, usually a wait counted from the wrong moment or a test that blocks its daemon. Two rules
  keep them away:
  - **A test never sleeps its thread while its daemon works.** `TestDaemon` runs on the test's
    tokio runtime, single-threaded by default: `std::thread::sleep` freezes it.
    `tokio::time::sleep(..).await` instead; a sleep that never runs on that runtime (a sync
    `#[test]`, a thread of its own, the setup or the teardown), or blocks it on purpose, says so
    with `// blocking: <why>`. `make fast` checks it in `crates/pdo/tests/`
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
  front's shared module, `Cargo.toml` / `Cargo.lock`) and takes no ADR number
  (ADR-0095).
  It writes its CHANGELOG entry under `## Unreleased`, the first entry, in English and without
  ticket ids: what changes on screen, the new seams, the breaking changes. A new ADR is born
  `docs/adr/draft-<slug>.md`. The binary embeds the CHANGELOG for "What's new", which hides
  `Unreleased`. `crates/tidy/tests/changelog.rs` checks it in `make fast`: English ASCII, no
  ticket id, no issue number, no « » quotes. `.gitattributes` merges `CHANGELOG.md` with the
  `union` driver, so two tickets adding a bullet at the same place merge without a conflict: both
  lines are kept.
- **Merged `integration/*` branches are throwaway** — delete once merged (skill's *Cleanup*); never
  pile new work onto an already-merged branch.

## `integration/*` -> `main`

The version, the CHANGELOG and the ADR numbers are set here, once per story:

1. Bring the integration branch up to date with `main`, then `make e2e`: the frontend's Playwright
   suite, which no ticket runs. It must be green.
2. `make release-bump DRY_RUN=1` prints the semver level the conventional commits since the last
   tag propose (`feat` a minor, `fix` a patch, `!` or `BREAKING CHANGE:` a major, any other commit a
   patch) and the plan. The agent **confirms the level** (with the maintainer when the commits
   do not tell a break the story made), then runs `make release-bump`, with `LEVEL=` to force
   another one (`API_LEVEL=` for the extension API).
3. The command bumps the workspace, the extension API, the front's shared module and
   `Cargo.lock`, turns `## Unreleased` into the version's entry and numbers the draft ADRs,
   rewriting their citations. Check the diff, commit `chore(release): vX.Y.Z` on the integration
   branch, then merge into `main`. A version bump pushed to `main` is a release (tag on version).
4. **A story that changes the extension kit** writes the release order of the three repositories
   in its PR (Release section): the core merged and tagged, then `Loulen/pdo-extensions` pins the
   kit on that tag and publishes, then the Distribution. The steps are in
   `docs/reference/extension-release.md` › *Release order, when a story changes the kit*. Never
   squash such a story: the extensions pin a commit of its integration branch until the tag exists.

> Grows past solo? Revert to the skill's full flow (add `develop`, gate integration→main on HP + a
> human merge) and shrink or delete this file.
