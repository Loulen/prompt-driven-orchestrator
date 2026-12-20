---
level: minor
---

- Releases are cut by the CI of `main`: each change writes its CHANGELOG entry and its semver level
  (`level: patch|minor|major`, and `api:` when it touches the extension API) in a file of its own,
  `changelog.d/<ticket>-<slug>.md`, instead of under a shared `## Unreleased`. On every push to
  `main`, the CI takes the highest level of the fragments left, bumps the versions, assembles the
  fragments into the version's entry, numbers the draft ADRs, commits `chore(release)`, tags it and
  publishes, one push after the other in their order. `make release-bump DRY_RUN=1` shows the plan;
  `make unreleased-to-fragment` moves a former `## Unreleased` entry into a fragment.
