<!-- PDSF:BEGIN -->
## PDSF skills

The PDSF skills are installed under `.agents/skills/`. Invoke any of them as `/<skill>` (e.g.
`/build-factory`) — your harness loads the skill's markdown into context on demand. This block is
managed by the installer; `/build-factory` refines it with the method constants and the workflow map.

Git flow — every instance must know it:

@.agents/skills/git-flow/SKILL.md

**Next step: run `/build-factory`** to wire this project's backlogs, triage, and domain.
<!-- PDSF:END -->

## Form rules

Checked by `make test`; follow them before writing, a miss costs a rerun.

- **CHANGELOG**: never edited by hand; a change writes a fragment `changelog.d/<ticket>-<slug>.md`
  (frontmatter `level: patch|minor|major`, `api:` when it touches the extension API, see
  `changelog.d/README.md`). Its entry: English ASCII, no ticket id (`CORE-158`), no issue number
  (`#12`), no « » quotes (write `"…"`), no ADR draft (`draft-<slug>`). Checked by
  `crates/tidy/tests/changelog.rs`, at every level of `make test`.
- **File size**: at most 400 lines per production file, Rust and TypeScript (tests not counted).
  Checked by `crates/tidy/tests/file_size.rs`, at every level of `make test`.
- **Tests**: extend before you create. A behaviour is one more step of the scenario that already
  passes there, or one more row of a table; a new test needs another starting point or another path.
  Each area has a number of tests that may only go down, `crates/tidy/test_limits.txt`, checked by
  `crates/tidy/tests/test_count.rs` at every level of `make test`. When an expected result changes,
  read each changed line, even if a tool wrote it, and say in the PR why it is right. How to write
  them: `/tdd`.
- **Product name**: never written in the front's source; read it through `brandName()`. Checked by
  `frontend/src/designSystem.guards.test.ts` (vitest), in `make test` on a frontend diff (UNIT
  hands it to `vitest related`) and in `SCOPE=FULL`.

## Contributing

For any feature, bug fix or other contribution, follow @CONTRIBUTING.md

## Agentic tests (concept)

Apex of the pyramid: a subagent drives the **real running system** through its **primary
surface** — here the PDO web UI, with the daemon's HTTP API and the filesystem as
probes — along a journey, probing internals only when the surface isn't enough. It
sits **above end-to-end tests**: the QA pass, performed by an agent instead of a human. Two levels:

- **Happy Path (HP)**: curated suite (**at most 3 HP**), core value, under
  `docs/test-scenarios/`. Run + reported at the **integration→main** merge, on request (see
  `docs/agents/git-flow.md`).
- **Feature Path (FP)**: **executable** acceptance criteria of a ticket (in the ticket body,
  **throwaway**). Ticket→integration **auto-merge** gate: green FP + no blocking finding, on
  top of build + tests.

Runner: `/agentic-tests`. Format & inventory: the `agentic-tests` skill's `SCENARIO-FORMAT.md`.
Driving PDO during a journey: `docs/agents/run-scenario.md`.

## Dev workflow

For a technical ticket (an agent working task, assigned to `agent:agent`): branch per Git flow, then run **`/implement`** — the three-role
loop. It drives `/tdd` (red → green at the agreed seams) on the lower pyramid tiers, an
**independent** `/code-review` on the diff, and a subagent that runs `/agentic-tests` on the
ticket's Feature Path — driving the running system through its **primary surface** and reporting
findings, so validation is an actual step, not just a suggestion. It iterates until build + tests
+ FP are green with no blocking finding, then merges per Git flow. Refactoring belongs to the
review stage, not the red → green cycle.

Subagents are the **baseline** — `/implement` uses them where available and degrades to a
sequential `/tdd → /code-review → /agentic-tests` run otherwise.

## Build and tests

`pdo-daemon` embeds the web UI, built by `crates/pdo/build.rs`, which needs `frontend/node_modules`.

- `PDO_SKIP_FRONTEND_BUILD=1`: any cargo build or test that does not need the UI, in a worktree
  without `frontend/node_modules`. The debug binary serves a placeholder page instead.
- `PDO_FRONTEND_DIST=<absolute path>`: embeds an already built UI (a distribution, a smoke by hand).
  Only an exported value counts: `.cargo/config.toml` resets one set by a parent directory's
  `.cargo/config.toml` (a clone nested in another cargo project builds its own UI). That parent
  must use the table form `{ value = "…", relative = true }`: a bare string fails to merge.
- `make test` (UNIT, INTEGRATION) sets `PDO_SKIP_FRONTEND_BUILD=1` by itself on a plan without
  frontend step. `make test SCOPE=FULL` removes it and builds the UI (it installs the front deps).
  Never export it before `bash tests/smoke.sh`: the smoke checks the built UI.
- From a PDO node, `cargo nextest run -p pdo-daemon --test it` and `pnpm run e2e` need no manual
  cleanup: both strip every inherited `PDO_*` but the build knobs (`KEPT_PDO_VARS`), so the node's
  token, daemon URL and Run never reach a test daemon or its children.

## Git flow

Simplified vanilla git flow, relaxed for a solo repo: **`docs/agents/git-flow.md` overrides the
skill** (no `develop`, `integration/*` → `main`; `make stress` for a test that fails only under
load). Verification is one command at three levels, `make test SCOPE=UNIT|INTEGRATION|FULL`
(UNIT by default): UNIT while you work, INTEGRATION once per ticket on its final SHA, FULL once
per story by the CI of the PR to `main`; `docs/agents/git-flow.md` › Verification levels says
what each runs, when and where. A run that may pass the 10-minute Bash cap runs in the
background, verdict from the exit file and the `GATE:` line, per `docs/agents/git-flow.md` ›
Running a long check.

## Agent skills

### Business backlog
PDO's Project extension (`pm`, `pdo ext pm`, the `pm` skill): Tâches for human consideration of the Backlog `CORE`; raw items enter `Needs triage`; a batch of items becomes one story, the maintainer names it in the prompt. See `docs/agents/business-backlog.md`.

### Technical backlog (issue tracker)
Same Backlog `CORE`, agent working tasks (assigned to `agent:agent`); the spec is a sub-page of the story; extension-only work goes to the `PM` / `IAM` Backlogs (the Distribution's repository, `Loulen/acogni-driver`; `Loulen/pdo-extensions` is the public repository of the open source extensions). GitHub issues are for outside reports only (entry: the « Report a bug » window); never `gh issue create`. See `docs/agents/issue-tracker.md`.

### Triage labels
Internal: the CORE board (entry `Needs triage`; `Full auto` is set by humans only) and the Property `assigned` (`agent:agent` for agent working tasks). GitHub labels only on external issues. See `docs/agents/triage-labels.md`.

### Domain docs
Single-context: `CONTEXT.md` + `docs/adr/`. See `docs/agents/domain.md`; where a new file goes: `docs/agents/module-layout.md`.

### User-story layout
Default layout for business user stories. See `docs/agents/us-format.md`.
