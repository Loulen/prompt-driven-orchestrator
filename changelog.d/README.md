# Changelog fragments

Each change writes its entry of the [CHANGELOG](../CHANGELOG.md) here, in a file of its own named
`<ticket>-<slug>.md` (`CORE-12-faster-gates.md`), so that two branches never edit the same lines
(ADR-0095):

```markdown
---
level: minor
api: minor
---

- What changes on screen, the new seam or the break (marked **Breaking**), in the user's terms.
```

- `level`: `patch`, `minor` or `major`, what the change asks of the workspace's version.
- `api`: only when the change touches the extension API (`crates/pdo-extension-api/`, the kit, the
  front's shared module): its level. A `major` counts as a `minor` while the API is 0.x; without
  any `api`, the API moves by a patch.
- The entry: English ASCII, no ticket id, no issue number, no « » quotes, and no ADR draft
  (`draft-<slug>`): the release numbers it, and its `ADR-NNNN` would be a ticket id in the CHANGELOG.
  `crates/tidy/tests/changelog.rs` checks the name, the frontmatter and the entry at every level
  of `make test`; `make release-bump` checks them again before it writes anything.

Nobody edits `CHANGELOG.md` nor a version by hand. On each push to `main`, the CI
(`.github/workflows/release-on-main.yml`) takes the highest level of the fragments left, bumps
the versions, assembles the fragments into the version's entry on top of the CHANGELOG, deletes
them, numbers the draft ADRs, commits `chore(release): vX.Y.Z`, tags it, and the tag publishes.
`make release-bump DRY_RUN=1` prints that plan locally.
