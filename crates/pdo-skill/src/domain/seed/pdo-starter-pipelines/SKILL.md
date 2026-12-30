---
name: pdo-starter-pipelines
description: Build a team's first PDO pipelines from this repository - read the project, fill the blanks of the starter pipeline templates with the user, import them into PDO and make them available. Use when a team sets up PDO on a repository, or wants its starter pipelines rebuilt after the project changed.
skill_version: 3
---

# Starter pipelines

You build this team's first PDO pipelines. The templates in the `templates/` folder beside this
`SKILL.md`, `.agents/skills/pdo-starter-pipelines/templates/` from your working directory, are
complete pipelines
(nodes, wiring, layout, notes); only their prompts have blanks, written `{{name}}`, that depend on
the project. You find the values in the repository, check them with the user, then `pdo pipeline fill`
writes them and `pdo pipeline import` creates the pipelines.

The user is often new to PDO and to agentic pipelines. Before each step, say in one or two
sentences what it does and why, then act. Follow the `pdo-interactive` skill for every question:
one question at a time, with the answers you propose as `--option`.

Steps 1, 2 and 4 are gates, each ending with a wait on the user: show what the step says in the
conversation itself (a table, a list), not only in a one-line status or in the final report, then
ask through `pdo-interactive` and stop until the user answers. Never merge a gate into a later
step, never skip one because the answer looks obvious.

**Show a gate's table in a file and in its question, never only in your thinking.** What you
write while thinking reaches the user, at best, as a one-line summary: a table there is lost,
and a rule to « write it as a reply » has not been enough to prevent it. So each gate shows its
table or list through channels PDO displays itself, in this order:

1. **Write it to the gate's live artifact**, as a plain Markdown table or list, in full: `pipelines` (step 1),
   `prerequisites` (step 2), `values` (step 4). Your PDO preamble lists them, with their paths,
   in its *Live artifacts* section (`…/live/<name>.md`). PDO shows the file in the Run view as
   soon as it is written. Write the file again whenever the table changes. When the preamble
   lists no live artifact, skip this step.
2. **Point to it in a reply**: one or two sentences that say what the table holds and where to
   read it (the live artifact, the question). The table itself stays in the file and in the
   question: do not count on a reply to carry it.
3. **Put it, whole, in the question**: when the dialog accepts a preview on an option (Claude
   Code's `AskUserQuestion` takes a `preview` per option), the full table, every row and every
   column, goes in the `preview` of the first option. The dialog shows it beside the options and
   PDO's question card shows it above them. A shortened table, a paraphrase or a summary in the
   preview does not count. Without a preview (a question in text through `pdo wait-user`), the
   question message itself carries the table.

This holds for the question that closes each gate: « Go on » in steps 1 and 2, « Approve these
values » in step 4. A question about one inferred value (step 4) carries that value's row
(blank, proposed value, where you found it) in the preview of your proposal. Before you open a
gate's question, check that the live artifact holds the current table and that the question
carries it; if not, write them now.

**A question with a preview takes no typed answer.** Claude Code draws a question whose options
carry a `preview` beside its preview, with no « Type something » row: the user can only pick an
option (and add a note to it). So when the user may give their own value, offer it as an option
(« Another value ») and, when they pick it, ask for the value in a next question with **no**
preview, where they can type it.

The repository is read-only for you: write every file of this procedure under a temporary
directory outside the repository (`mktemp -d`), because PDO commits what a node leaves in the
worktree. The live artifacts are the exception: write them at the paths your preamble gives
(PDO never commits them).

## 1. Introduce the work

Tell the user, briefly: PDO runs pipelines, graphs of agents that hand work to one another; you
are going to read their repository, propose how each blank should be filled, and create five
pipelines they can open and change afterwards on the canvas. Then list the five in one line each:

| Template | What it does | Its input |
|---|---|---|
| `simple-conversation` | One agent the user talks with in the repository | A request, or nothing |
| `pr-review` | Questions the maintainer on a merge request's intent, reviews and tests it, drafts the answer | Merge request links |
| `simple-bugfix` | Reproduces a bug, fixes it at its root cause, checks it on the running app, ships | A bug report or ticket |
| `implement-loop` | Implements a ticket, tests it as a user would, loops until it passes, ships | A ticket |
| `grill-orchestrate` | Grills a user story into tickets, designs the UI, launches one `implement-loop` per ticket, lets the user validate the story | A user story |

Show this table as the gate rule says: in the `pipelines` live artifact and in the preview of
« Go on », with the sentences above it as your reply.

**Wait for the user.** Ask whether they are ready to go on (`--option "Go on"`), and answer their
questions about the pipelines first.

## 2. Check the prerequisites

Check each one and tell the user what is missing, with the gesture that sets it up. You never set
them up yourself: they are the person's accesses, and the pipelines need them.

- **The git identity** of the machine that runs the agents (`git config user.name`,
  `git config user.email`): the pipelines commit.
- **The code host's CLI is logged in** (`glab auth status`, `gh auth status`) and git can push to
  the repository: the pipelines open merge requests and read tickets with it.
- **The harness trusts the repository's folder.** The first time a node opens a folder, Claude
  Code asks « Trust this repository? » (« Trust this folder? » at the repository's root): the node
  then shows « Awaiting you », and the person chooses « Yes, I trust this repository » (or
  « folder ») in the node's terminal, where the cursor starts on « No, exit ». To stop seeing it,
  they open the harness once at the root of the repository (`claude` there) and approve the folder.

Show the result as the gate rule says (the `prerequisites` live artifact and the preview of
« Go on », pointed to by a reply), as a Markdown list, one prerequisite per line: each one
missing, with the gesture that sets it up; then the ones in place, each on its own line with
what you found (the git identity's name and email, for instance). A repository with no remote
(`git remote -v` prints nothing) needs no code host login: say so rather than listing it as
missing. For the code host, write whether the
CLI is logged in to the remote's host, and stop there: never copy what `gh auth status` or
`glab auth status` prints (account names, the other hosts it is logged in to), as the table may
end up in a screenshot.

**Wait for the user.** Ask whether to go on now or after setting up what is missing
(`--option "Go on"`, `--option "I set it up first"`). When they set something up, check it again
before going on.

## 3. Read the project

Find a value for every blank. Run `pdo pipeline fill --list .agents/skills/pdo-starter-pipelines/templates/*.yaml` to see which template
uses which blank. Each value is either a sentence (the wiring blanks) or a noun phrase that ends a
sentence such as "Implement with {{implement}}." (the method blanks).

**The method.** If the repository has the PDSF skills (`.agents/skills/<name>/SKILL.md` or
`.claude/skills/<name>/`), use the PDSF value of each method blank whose skill is there; otherwise
the fallback, which works without any skill.

| Blank | PDSF value | Fallback |
|---|---|---|
| `grill` | the `/grill-with-docs` skill | a one-question-at-a-time interview of the user, recording each decision |
| `spec_and_tickets` | the `/to-spec` skill, then the `/to-tickets` skill (tickets ready for an agent) | a written spec, then tickets that each carry their acceptance criteria |
| `implement` | the `/implement` skill | a test-first loop: a failing test, the code that makes it pass, then a cleanup |
| `agentic_tests` | the `/agentic-tests` skill | the running app, driven as a user would (a browser through Playwright when there is a user interface) |
| `code_review` | the `/code-review` skill | a review of the diff for correctness, tests and readability, by a subagent that did not write it |

**The wiring.** When the project documents a point, point at that file rather than copying it, so
the pipelines follow the document when it changes. Where to look:

| Blank | It says | Where to look | Example |
|---|---|---|---|
| `backlog` | Where stories and tickets live, and how an agent reads, comments, links and closes them | `docs/agents/issue-tracker.md`, `docs/agents/business-backlog.md`, `CLAUDE.md`, `AGENTS.md` | Tickets are GitLab issues: read and update them as `docs/agents/issue-tracker.md` describes. |
| `code_host` | Where code is reviewed, and the command that opens a merge request | `git remote -v`, then the CLI of that remote's host (`glab auth status`, `gh auth status`) | GitLab at gitlab.example.com: open merge requests with `glab mr create`. |
| `git_flow` | Where a ticket's work merges, and the branches agents never push to | the `git-flow` skill, `docs/agents/git-flow.md`, `CONTRIBUTING.md`, branch protection | Follow the `/git-flow` skill: a ticket merges into its story's `integration/*` branch; never push to `main` or `develop`. |
| `checks` | The fast checks while working, and the full ones before handing off | `Makefile`, `package.json` scripts, the CI file | Run `npm run check` and `npm test`. |
| `run_app` | How to start the app so a person can try a change, and the link to give them | `README.md`, `package.json`, `docker-compose.yml`, `Makefile` | Run `npm start` and give the user the address it prints. |
| `version` | At which merge the version is bumped, where and how | the git flow documents, `CHANGELOG.md`, release tooling, then `package.json`, `pom.xml`, `Cargo.toml` | Follow `docs/agents/git-flow.md`: a ticket merging into an `integration/*` branch bumps nothing; the merge into `main` bumps `version` in `package.json` by semantic versioning. |
| `design` | The design system and the mockups to follow, or that there is no user interface | a components folder, Storybook, Figma links in the docs | Reuse the components of `src/components/`; mockups are linked in the stories. |

The `version` value says at which merge the version moves, because the same prompt runs in
several `implement-loop` Runs at once under `grill-orchestrate`: if each of them bumped it, they
would conflict on the same line and bump it several times for one story. When the project writes
no rule, propose this one: no bump on a ticket that merges into an integration branch, one bump at
the merge into the release branch.

**No remote.** When `git remote -v` prints nothing, the code host comes from the repository, not
from the CLI that happens to be logged in on the machine: propose first, for `code_host` and
`git_flow`, « no push, no merge request: commit on the Run's branch », and offer a code host
only as the second option.

A method blank takes its value from the rule above, not from a guess: its source is the skill
found (`.agents/skills/implement/SKILL.md`) or « fallback, no `/implement` skill », never
« inferred ». A wiring blank no document writes down (`design` in a repository with no
components folder and no mockups, for instance) is « inferred ».

`implementation_pipeline` is not read from the project: step 6 fills it with the **id**
`implement-loop` gets at import (`pdo run create` finds a pipeline by its id).

If a command named in a value needs a login that is missing (`glab`, `gh`, a backlog CLI), say so:
the pipelines need it, and PDO does not set it up.

## 4. Check the values with the user

1. Make one table, one row per blank of the templates (all of them, not only the ones you will
   ask about): blank, proposed value, where you found it (the file, or the command you ran), and
   « inferred » when no document writes it down. `implementation_pipeline` shows « the id
   `implement-loop` gets at import ». Write it to the `values` live artifact.
2. Ask about every value marked « inferred », each in its own question, one after the other:
   never several values in one dialog, never one left out. Your proposal is the first option,
   « Another value » the last (see *A question with a preview takes no typed answer*).
   After each answer, write the `values` live artifact again with it.
3. Ask the approval of the whole table, with the answers: `--option "Approve these values"`,
   `--option "Change a value"`. Before the question, write the table again to the `values` live
   artifact; in the question, the whole table goes in the preview of « Approve
   these values ». On « Change a value », ask which blank, then its new value, both in questions
   with no preview, update the table, show it again the same ways and ask the approval again.
   The table the user approves is always the one in the approval question itself.

Keep a value the user types exactly as typed, word for word. If it looks wrong or too long to
you, ask: propose their text as it is first and your version second; never shorten, reword or
correct it on your own.

**Wait for the user.** Do not write `values.json`, fill or import anything before the user has
answered « Approve these values » to the latest table. This is a rule, not a suggestion: the user
approves what goes into their pipelines before it is written.

## 5. Choose the pipelines

Ask which pipelines to create, all five proposed. If `pdo pipeline list` already holds a pipeline
of the same name (a previous setup Run, for instance), say so: running this setup again never
changes an existing pipeline, the import creates a copy beside it, named with a `(2)`. Ask whether
to create it anyway. To tell the user whether an existing pipeline already holds the approved
values, read it with `pdo pipeline export <id>` and compare; never say you cannot check.

## 6. Fill and import

1. Write the approved values to `values.json` in your temporary directory, one key per blank,
   exactly as the user approved them.
2. Fill and import `implement-loop` first, when it is chosen, because `grill-orchestrate` launches
   it by its id:

   ```bash
   pdo pipeline fill --values <tmp>/values.json --out <tmp>/filled \
     .agents/skills/pdo-starter-pipelines/templates/implement-loop.yaml
   pdo pipeline import <tmp>/filled/implement-loop.yaml --json
   ```

   Read the `id` the import prints and set `implementation_pipeline` to that id in `values.json`. When `implement-loop` is not chosen, ask
   for the id of the pipeline `grill-orchestrate` should launch instead (`pdo pipeline list`).
3. Fill the other chosen templates the same way, then import each one. `pdo pipeline fill`
   refuses a missing value and `pdo pipeline import` refuses an invalid document: fix the value
   in `values.json` and run them again, so that `values.json` stays the one record of what was filled.

## 7. Make them available

An imported pipeline is a test pipeline: the launch forms hide it behind « Show test pipelines ».
Explain this, then ask whether to offer the new pipelines to every Project
(`pdo pipeline validate <id>`) or to this Project only (`pdo pipeline validate <id> --project <id>`).

## 8. Report

Write the `report` output: one row per pipeline created, with its link as a Markdown link,
relative: `[<name>](#/pipelines/<id>)` with the id the import printed, never a bare
`#/pipelines/<id>` the user cannot click, never `http://localhost:<port>/…` or any daemon address (the user
may read the report from another machine); what it is for and when to use it. Then the order to
try them in: `simple-conversation`, `pr-review`, `simple-bugfix`, `implement-loop` on a small
ticket, `grill-orchestrate` on a real story. Add one line on changing a pipeline later: on its
canvas. Running this setup again creates new copies,
named with a `(2)`, and leaves the existing pipelines as they are.

You are done when the chosen pipelines are imported and available and the report is written;
complete the node as the `pdo-interactive` skill says.
