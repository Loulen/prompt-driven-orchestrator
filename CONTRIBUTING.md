# Contributing to PDO

Thanks for helping! Bug fixes, docs and features are all welcome.

## For humans

1. **Fork** the repository and branch from `main`.
2. **Run `make test SCOPE=INTEGRATION`** before you push. It must be green (the PR's CI runs `SCOPE=FULL`). You need Rust (stable), Node.js 22.6+ (a test loads TypeScript with type stripping),
   pnpm and cargo-nextest; `make help` lists every command.
3. **Open a pull request** against `main`, in the format below. A PR that doesn't follow it won't be
   reviewed.

Found a bug and don't want to fix it? In PDO, press Ctrl+K and pick *Report a bug…*.

### PR format

GitHub fills it in from [the template](.github/pull_request_template.md). Keep each section short.

| Section | What goes in it |
| --- | --- |
| **What** | One or two sentences a user understands: what changes, for whom. |
| **Before / after** | Two system sequence diagrams in Mermaid, the user and PDO as one box. Always. |
| **To see** | UI change with an interaction: an MP4 of it. Static UI change: a screenshot. No UI change: delete the section. |
| **Checked** | What you ran and its result. |
| **Risks** | Breaking changes, migrations, extension API. Delete if none. |

### License

PDO is licensed under the [Apache License 2.0](LICENSE), with a [NOTICE](NOTICE). By opening a
pull request you agree that your contribution is released under the same license.

### Security

Never open a public issue for a security problem. Email the maintainer at the address on their
GitHub profile.

## For agents

- **The PR body follows [.github/pull_request_template.md](.github/pull_request_template.md).**
  `gh pr create --body` skips GitHub's template: write the body from it yourself.
- **Before / after**: two `sequenceDiagram` blocks with only `actor U as User` and
  `participant P as PDO`, five to eight messages each.
- **To see**: record on a demo daemon (`make demo-daemon`, see
  [docs/agents/run-scenario.md](docs/agents/run-scenario.md)) with Playwright, then
  `gh pr create --body-file pr.md --attach ./journey.mp4`.
- **Checked**: only what you actually ran, with its count (`make test SCOPE=INTEGRATION` 9/9, Feature Path 5/5).
- **The repository is public**: no secret, token, client name, internal URL, prompt or transcript.
- Team members branch in this repository instead of forking, per
  [docs/agents/git-flow.md](docs/agents/git-flow.md). A story PR (`integration/*` -> `main`) adds
  the **Release** section of the template.
