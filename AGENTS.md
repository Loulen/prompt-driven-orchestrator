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

Checked by the gates; follow them before writing, a miss costs a gate rerun.

- **CHANGELOG**: English ASCII, no ticket id (`CORE-158`), no issue number (`#12`), no « » quotes
  (write `"…"`). Checked by `crates/tidy/tests/changelog.rs`, in `make fast`.
- **File size**: at most 400 lines per production file, Rust and TypeScript (tests not counted).
  Checked by `crates/tidy/tests/file_size.rs`, in `make fast`.
- **Product name**: never written in the front's source; read it through `brandName()`. Checked by
  `frontend/src/designSystem.guards.test.ts` (vitest), in `make scoped` on a frontend diff and in
  `make gate`.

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
- `make scoped` sets `PDO_SKIP_FRONTEND_BUILD=1` by itself on a plan without frontend step.
  `make gate` removes it and builds the UI (it installs the front deps). Never export it before
  `bash tests/smoke.sh`: the smoke checks the built UI.
- From a PDO node, `cargo nextest run -p pdo-daemon --test it` and `pnpm run e2e` need no manual
  cleanup: both strip every inherited `PDO_*` but the build knobs (`KEPT_PDO_VARS`), so the node's
  token, daemon URL and Run never reach a test daemon or its children.

## Git flow

Simplified vanilla git flow, relaxed for a solo repo: **`docs/agents/git-flow.md` overrides the
skill** (no `develop`, `integration/*` → `main`, ticket gate = `make gate`; `make fast` and
`make scoped` while you work; `make stress` for a test that fails only under load). `make scoped`
takes 10 to 30 min and `make gate` 30 to 45 min, above the 10-minute Bash cap: run them in the
background, verdict from the exit file and the `GATE:` line, per `docs/agents/git-flow.md` ›
Running a long gate.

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
