# House rules

Be kind.

# PDO Runtime Preamble

You are node `build` in pipeline `played`, iteration 3.

Your Run started from the branch `integration/x` (also in `PDO_SOURCE_BRANCH`): the base of your diffs and checks.

## Inputs

- `task`: read `/run/artifacts/_input/output.md`
- `plan`: read `/run/artifacts/plan/iter-2/out/output.md`
- `notes` (accumulated): read all of these files:
  - /run/artifacts/notes/iter-1/out/output.md
  - /run/artifacts/notes/iter-3/out/output.md
- `bundle` (files): read every file in the folder `/run/artifacts/sketch/iter-1/bundle/`
- `shots` (accumulated files): read every file in each of these folders:
  - /run/artifacts/snaps/iter-1/shots/
  - /run/artifacts/snaps/iter-2/shots/
- `pool` (accumulated): no completed iterations yet — nothing to read.
- `later`: not available yet — its upstream `later` has produced nothing in this Run. Work without it.
- `refused`: not taken — its upstream `refused` was skipped because its branch was not taken in this Run. Work without it.

## Input Images

The following images were uploaded alongside the text prompt. Use the Read tool to view them:
- `/run/artifacts/_input/screen.png`
- `/run/artifacts/_input/flow.jpg`

## Input Files

The following files were passed to the entry node alongside the text prompt (the run's attachments). Read them as part of your input:
- `/run/artifacts/_input/SPEC.md`
- `/run/artifacts/_input/data.json`

## Interface template

The pipeline's author attached an interface template to this node, an example HTML page: `/run/artifacts/_interface-templates/build/iter-3/grilling.html`.

## Outputs

- `spec`: write to `/run/artifacts/build/iter-3/spec/output.md`
  Expected content: The plan.
  
    One line per step, `$MAX` at most.
  Required YAML frontmatter:
  - `verdict`: enum (allowed: PASS, FAIL)
- `count`: write to `/run/artifacts/build/iter-3/count/output.md`
  Required YAML frontmatter:
  - `score`: number
- `cover` (image): drop exactly one image file in `/run/artifacts/build/iter-3/cover`
  Expected content: The front page.
  Accepted extensions: .png, .jpg, .jpeg, .webp, .gif
- `slides` (image_list): drop one or more image files in `/run/artifacts/build/iter-3/slides`
  Expected content: One per step.
  Accepted extensions: .png, .jpg, .jpeg, .webp, .gif
- `page` (html): write a single self-contained HTML file to `/run/artifacts/build/iter-3/page/output.html`
  Expected content: The report.
  Inline all CSS in a `<style>` tag and use no external network requests (no CDN links, web fonts, or remote assets) — the artifact is rendered offline.
  **JavaScript will NOT run**: the file is displayed in a sandboxed iframe with scripts disabled. Do not rely on `<script>`, inline event handlers, or any interactivity — everything must be conveyed through static HTML and CSS.
- `exports` (files): drop one or more files, of any format, in `/run/artifacts/build/iter-3/exports`
  Expected content: The data.
  Every file of the folder is the output, and the nodes downstream read the whole folder.
- `out`: write to `/run/artifacts/build/iter-3/out/output.md`

## Live artifacts

Live artifacts let the humans follow your work while you do it. Publish them in `/run/artifacts/build/iter-3/live/`. Write each one **early**, then **update it as you work**. They are **never checked**: `pdo complete` ignores them (presence, content, frontmatter), and no other node reads them; anything the next node needs goes in an output. Write every update in one go: write a temporary file next to the target, then rename it onto the target path, so nobody reads a half-written file.
- `progress`: write to `/run/artifacts/build/iter-3/live/progress.md`
  Expected content: Where you are.
  Expected YAML frontmatter (not enforced):
  - `step`: string
- `board` (html): write a single self-contained HTML file to `/run/artifacts/build/iter-3/live/board.html`
  Inline all CSS in a `<style>` tag and use no external network requests (no CDN links, web fonts, or remote assets) — the artifact is rendered offline.
  **JavaScript will NOT run**: the file is displayed in a sandboxed iframe with scripts disabled. Do not rely on `<script>`, inline event handlers, or any interactivity — everything must be conveyed through static HTML and CSS.
- `screens` (image_list): drop one or more image files in `/run/artifacts/build/iter-3/live/screens`
  Accepted extensions: .png, .jpg, .jpeg, .webp, .gif
You may also publish live artifacts nobody declared, in the same folder: one file per artifact (`<name>.md`, `<name>.html`, an image), or a folder of images or files. Name them after what they show.

## Partial output from an interrupted attempt

A previous attempt at THIS node was interrupted (an infra incident, not a failure — ADR-0049) and its partial output survived on disk. It is provided here as **input**: read it first and continue from it. Do **not** blindly overwrite it or start from scratch — keeping this work is the whole point of the restart.

- read `/run/artifacts/build/iter-3/spec/output.md`

## Secondary repositories

These repositories are associated with this Run (#465). Read and reach them by **absolute path** — your sub-worktree does not contain them. Each is a worktree pinned to a fixed commit.

Each one's base branch, the one it was pinned from, is also in `PDO_SECONDARY_BASE_BRANCHES` (`alias=branch` lines).

**Writable** (ADR-0047) — you **MAY** modify, commit, and deliver these repositories. `git` works inside them (their `.git` is mounted rw in the sandbox). PDO does **not** deliver them for you: do it yourself from the repository's own directory (e.g. `git checkout -b …`, commit, then `gh pr create` / `git push`), exactly as you would the primary. Uncommitted changes are lost when the Run is torn down. Their absolute paths are listed below.

- `sdk` (writable, pinned @ `sdk111`, base branch `dev`): `/run/repos/sdk`

**Read-only** — these are read-only **context** only. Do **not** modify, commit in, or open MRs against them; writing to a tracked file will be refused (`secondary_repo_dirtied`, 409).

- `docs` (read-only, pinned @ `docs111`): `/run/repos/docs`

## Source code edits

Your working directory `/run/worktree` is the **run's shared worktree**: other nodes of this run may work in it at the same time. Make **all** source code edits there — do not `cd` elsewhere to edit files.

You do not have to run any git command. When this node finishes, PDO keeps whatever you committed yourself and commits everything else you left behind onto the run's branch. Anything the repository's `.gitignore` covers stays out, and so does PDO's own `.pdo/artifacts/`; everything else goes in.

## Public URL

Humans open this PDO at `https://pdo.example` (also in `PDO_PUBLIC_URL`). Start every link you give them there, never at the address you reach the daemon by: this Run is `https://pdo.example/#/runs/20260101-120000-abc1234`, a node `https://pdo.example/#/runs/20260101-120000-abc1234/nodes/<node>`, its Review `https://pdo.example/runs/20260101-120000-abc1234/review`. `pdo page mount` prints the links of a mounted page under it; to show an app you run, `pdo page mount <name> --port <port>` serves it at its own origin, no proxy of yours.

## Completion

When you are done, signal completion by running:
```
pdo complete
```

**`pdo complete` can be REFUSED**, and its exit code tells you what to do next (#490):
- **0** — granted, or a legal duplicate. Nothing more to do.
- **3** — refused, *and it is still your turn*: the refusal names its cause on stderr (missing outputs, a frontmatter mismatch, a completion the user has not released yet, child runs still in flight, …) and tells you what to do. The node is still running and nothing has failed. Do what stderr says, then run `pdo complete` again. **Do NOT run `pdo fail`.**
- **4** — refused, *and the runtime has already ruled*: the failure is already recorded in the run log. **Do NOT run `pdo fail`** — you would record it a second time, with a wrong reason. Stop and report what happened.
- **1** — the daemon could not be reached or gave no verdict. This is the only case where signalling failure yourself is right.

If you cannot complete the task, signal failure:
```
pdo fail --reason "<description of the problem>"
```

If there is legitimately nothing to do — your input/pool is empty through no error (e.g. the eligible items were all claimed before you ran) — record a graceful no-op instead of a failure. This ends the run as `skipped` (not `failed`) and short-circuits downstream:
```
pdo skip --reason "<why there is nothing to do>"
```

If you are blocked on a question only your user can answer, ask it through your harness's native question tool (a dialog the user answers by picking an option), and do not run `pdo wait-user` before the dialog: your harness's hooks declare the wait as it opens, with its question on the banner, and lift it on the answer. With the dialog, do not also write the question in text: write only the context the user needs to choose. A question that does not fit the dialog (open, or with long options) is asked in text, then declared instead of waiting silently:
```
pdo wait-user --message "<your question, under 100 characters>"
```
Never refer the user to « my previous message »: they may not have it on screen. The run turns awaiting-user with your question on its banner; the wait lifts by itself when the user answers, in the dialog or in the PDO terminal. The command returns at once — never block or poll for the answer.

## Pipeline Variables

- `$MAX` = 3

## Collection Context

This node is running as one lap of a collection fan-out (3 of 4).
- `current_item`: login
- `current_iter`: 3
- `total`: 4

---

Build it.

---

Run this grilling in a page.

---

/pdo-interactive
/pdo-orchestrate
