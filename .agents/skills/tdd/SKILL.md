---
name: tdd
description: Test-driven development. Use when the user or an orchestrating skill wants to build features or fix bugs test-first, mentions "red-green-refactor", or wants tests at pre-agreed seams.
---

# Test-Driven Development

TDD is the red → green loop. This skill is the reference that makes that loop produce tests worth keeping: what a good test is, where tests go, the anti-patterns, and the rules of the loop. Every section applies on every cycle — consult them before and during the loop, not after.

When exploring the codebase, read `CONTEXT.md` (if it exists) so test names and interface vocabulary match the project's domain language, and respect ADRs in the area you're touching.

## What a good test is

Tests verify behavior through public interfaces, not implementation details. Code can change entirely; tests shouldn't. A good test reads like a specification — "user can checkout with valid cart" tells you exactly what capability exists — and survives refactors because it doesn't care about internal structure.

See [tests.md](tests.md) for examples and [mocking.md](mocking.md) for mocking guidelines.

## Extend before you create

A **scenario** follows one real path and compares everything that comes out of it: the state, what is shown, the calls sent, the announcements. Comparing the whole also catches what should not be there.

For each behaviour, in this order:

1. Find the scenario or the table that already passes through this code. Search the area by the route, the screen or the function, not by the ticket.
2. Add the behaviour to it: a step, a line of the expected whole, a row. A pure rule is a table with one row per case. A new field is a line in the test of the whole document.
3. Create a scenario only for another starting point or another path. Its area must stay within `crates/tidy/test_limits.txt`; rows of a table are not counted.

The step or the row goes red without the change: this is what closes an acceptance criterion (ADR draft-une-etape-de-scenario-ferme-un-critere). Check each behaviour at one level, the lowest that sees it.

Replacing existing tests takes two proofs: as many planted defects caught as before, and every bug fixed in the area over the last three months, put back in the code, turns the new suite red. The first alone hides losses.

Cut a scenario in two when its failure no longer names what broke. What follows the first failed assertion does not run.

On the frontend, `src/test/seen.ts` reads a screen as lines and `src/test/workspaceDaemon.ts` answers `fetch` from memory: `src/workspace/*.test.tsx` shows both. On the real daemon, `crates/pdo/tests/run_scoped_pipeline.rs`.

## Place in the pyramid

This skill covers the lower tiers — unit, component, and integration-style tests. At the **apex** sits the **agentic test** layer: a subagent drives the *running system through its primary surface* — the UI for a web app, the cloud CLI for infra, the warehouse for a data pipeline — along a nominal journey (the Feature Path). It does **not** replace the tiers below: error and edge cases belong here, not up there. See the `agentic-tests` skill and the concept in `CLAUDE.md`.

## Seams — where tests go

A **seam** is the public boundary you test at: the interface where you observe behavior without reaching inside. Tests live at seams, never against internals.

**Test only at pre-agreed seams.** Before writing any test, write down the seams under test and confirm them with the user. No test is written at an unconfirmed seam. You can't test everything — agreeing the seams up front is how testing effort lands on the critical paths and complex logic instead of every edge case.

Ask: "What's the public interface, and which seams should we test?"

When the shape of that interface is itself in question — how deep the module is, where the seam belongs, what the interface should expose — reach the **codebase-design** skill (model-invoked, so call it with the Skill tool) for the vocabulary. It is the shared source of the module, interface, depth, seam, adapter, leverage, and locality terms — a reference to consult, not a session to run.

## Anti-patterns

- **Implementation-coupled** — mocks internal collaborators, tests private methods, or verifies through a side channel (querying the database instead of using the interface). The tell: the test breaks when you refactor but behavior hasn't changed.
- **Tautological** — the assertion recomputes the expected value the way the code does (`expect(add(a, b)).toBe(a + b)`, a snapshot derived by hand the same way, a constant asserted equal to itself), so it passes by construction and can never disagree with the code. Expected values must come from an independent source of truth — a known-good literal, a worked example, the spec.
- **Horizontal slicing** — writing all tests first, then all implementation. Bulk tests verify _imagined_ behavior: you test the _shape_ of things rather than user-facing behavior, the tests go insensitive to real changes, and you commit to test structure before understanding the implementation. Work in **vertical slices** instead — one step or row → one implementation → repeat, each a thin end-to-end probe that responds to what the last cycle taught you.

## Rules of the loop

- **Red before green.** Write the failing test first, then only enough code to pass it. Don't anticipate future tests or add speculative features.
- **One slice at a time.** One seam, one step or row, one minimal implementation per cycle.
- **Refactoring is not part of the loop.** It belongs to the review stage (see the `code-review` skill), not the red → green implementation cycle.
