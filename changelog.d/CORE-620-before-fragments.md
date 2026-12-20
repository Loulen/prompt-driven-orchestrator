---
level: minor
api: minor
---

- One verification command for contributors: `make test SCOPE=UNIT|INTEGRATION|FULL` (UNIT by
  default) replaces `make fast`, `make scoped`, `make gate` and `make e2e`. Each level computes its
  plan from the diff since the branch the run started from (`BASE=`, else `PDO_SOURCE_BRANCH`),
  runs its steps from the cheapest to the most expensive, stops at the first failure and ends on the
  duration of each step. UNIT tests the touched crates alone and runs `vitest related`;
  INTEGRATION adds their dependents, clippy, `cargo check`, the exported types and doctests; FULL
  runs every CI step, E2E included. A doc-only delta stops after the structural checks; at UNIT,
  an embedded Markdown file such as the CHANGELOG no longer runs the tests of its crate. UNIT refuses a change to the extension contract's surface that neither raises
  `CONTRACT_MINOR` nor declares `Contract: unchanged (<why>)`.
- `make test` remembers: UNIT reruns only the steps that failed and those the delta since its
  last pass touches; INTEGRATION and FULL answer "already green on <sha>" at once on a commit
  already green at that level or above, with a clean tree and the same toolchain. `FRESH=1`
  forces a complete pass.
- The verification measured before and after: `make bench-gates REF="<before> <after>" PAIRS=default`
  applies the same diffs (a central crate, the front alone, CHANGELOG and docs, a one-line fix
  after a failure) on each ref and times every level it has; `make bench-replay RUN=<id>` sets the
  `make scoped` passes of a real Run against one UNIT pass now, iteration by iteration.
- Every node knows the branch its run started from: `PDO_SOURCE_BRANCH` (the branch the launch
  named, else the default the run retained) for agent and script nodes alike, one line of the
  agent's preamble, and each secondary repository's base branch in `PDO_SECONDARY_BASE_BRANCHES`
  (`alias=branch` lines) and on its line of the preamble.
- Fixed: in a tour, Next is disabled again when you undo a step that was already done when it
  opened, such as clearing the name "implementer" after Previous.
- Fixed: in the First run tour, reopening the folder explorer after picking the wrong folder starts
  at /tmp again, where the training repository is.
- Fixed: a tour step that lights two canvas cards, such as "Connect tester to End", brings both
  into view together: the second one is no longer left under the inspector.
- Fixed: the first card of the Overview tour now tells you to open the Runs tab first when you
  start the tour from another tab.
- Fixed: during a guided tour, a click on the dimmed area now applies a name you typed in a field,
  like any click outside the field, instead of keeping the field focused with the name unapplied.
- Pipeline inspector: when a port name is refused, the message scrolls into view instead of staying
  below the visible part of the pane. In the "First pipeline" tour, the step that names the second
  output lights that message too, instead of leaving it under the dimmed area.
- Fixed: a double-click on Next, Previous or Skip in a tour moves one step only: it no longer
  skips the step after.
- A Run created while it waits for a Runner no longer carries a blank "waiting" reason, remedy or
  link in the answer of POST /runs: a blank text from the Runner provider counts as nothing said.
- Daemon database: reads no longer wait for a write in progress, and each write costs fewer disk
  syncs. `pdo.db` switches to WAL at the first start, with nothing to do. To copy it, use
  `sqlite3 pdo.db ".backup copy.db"`, or stop the daemon and copy it with `pdo.db-wal` and
  `pdo.db-shm`.
- Page guide: a link may lead to a route of the page's own app (`#/administration/roles`) or to
  its index with a query (`./?x=1`), where both were refused. `pdo page mount --help` documents
  the guide format: `title` and `link` required, `text` optional, and every accepted link.
  A relative link holding a backslash is now refused: a browser reads it as `/`.
- Fixed: a Run created with an input and no name now shows its placeholder name "Untitled run ..."
  until it is renamed, even with the Pipeline Manager off, instead of having no name at all. The
  commit PDO writes for what a Node left uncommitted names the Run's Pipeline while the Run still
  has its placeholder name.
- New seam: an extension that opens a hosted session may name a pilot guard, an Operation of its
  own (`OpenSession::guarded_by`, `pilot_guard` on the wire). The core records it with the session
  and asks it, before its own Operation, for every gesture that drives the terminal: opening it,
  popping it out, taking control, laying a text, configuring and relaunching. Whoever it refuses
  gets no terminal at all, not even read-only. Sessions without a guard are unchanged.
- The terminal says why it stays empty: `GET /sessions/<id>/pty/access` answers how the
  caller may open a session's terminal, or the refusal its PTY upgrade gets, and the interface
  shows that sentence over a terminal it may not open. A refused "Detach to OS terminal" says
  its sentence in a toast instead of failing silently. The route answers `404` for a session
  with no terminal to open.
- A concealed refusal of the pilot guard answers `404`, with no sentence, on every gesture it
  guards by the session's id: the terminal, its access route, the window, configuring and
  relaunching.
- Fixed: "Detach to OS terminal" on a session absent from the daemon's tmux answers `404`, no
  terminal session, instead of a `500` when the window failed to attach. The access route and
  the window word that `404` as for a terminal a concealed refusal hides, so neither tells them
  apart.
