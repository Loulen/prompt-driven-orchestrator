# Issue tracker: PDO's Project extension (`pm`)

## Who tracks what

- **GitHub issues** of `Loulen/prompt-driven-orchestrator` carry **only reports from outside
  people** (open source contributors, Hedgencia…). See *External reports (GitHub)* below.
- **Everything an agent or Ippon carries** (story, spec, ticket, bug, idea) is a Tâche of the
  Backlog **`CORE`** in **`pm`**. Agents never run `gh issue create`.

Tickets and specs live in **`pm`**, the Project extension of the `pdo-dist` instance, in the
Backlog **`CORE`**, the same Backlog as the business stories (`docs/agents/business-backlog.md`),
with `type=tech`. Use the `pm` skill (`pdo ext pm …`) for all operations, never `gh issue` for
internal work. If `pdo ext` is unknown, the `pdo` on the PATH is not the Distribution: call
`$(brew --prefix pdo-dist)/bin/pdo`.

## Board statuses

The CORE board has these statuses (`pdo ext pm backlog show CORE`), and no other.

| Status           | Meaning, and who moves it                                                                                          |
| ---------------- | ------------------------------------------------------------------------------------------------------------------ |
| `Draft`          | An incomplete item only (missing information). Its author completes it, then moves it to `Needs triage`.            |
| `Needs triage`   | **The board entry.** The « Auto Triage » automatisation runs the `auto-triage` pipeline on it, which sets `Auto candidate` or `To grill`. |
| `Auto candidate` | Auto Triage's proposal: implementable without a grilling. The maintainer alone moves it to `Full auto` or `To grill`. |
| `Full auto`      | Agent-ready (`ready-for-agent`). The « Auto implement » automatisation starts `auto-implement-loop` and sets `In progress`. |
| `To grill`       | Needs a grilling with the maintainer first (`/grill-with-docs` → `/to-spec` → `/to-tickets`).                       |
| `In progress`    | Being worked on (a Run, or a grilled story).                                                                       |
| `In review`      | A PR awaits a human.                                                                                               |
| `Done`           | Set by the closing node once the merge is on the remote (see *Closing*).                                           |

The Property `dojo` (`Candidate` / `Ouvert`) is described in `docs/agents/triage-labels.md`.

## Conventions

- **Create a technical ticket** (from `/to-tickets`):
  `pdo ext pm tache create "<titre>" --backlog CORE --set "type=tech" --status "Full auto" --body-file ticket.md`
  (keep `--json | jq -r .reference` to chain). Every technical ticket carries `type=tech`.
  Entering `Full auto` launches an implement Run: a ticket whose blocker is not `Done` yet is
  created in `Auto candidate` instead, and moved to `Full auto` once its blocker closes.
- **Create any other item** (a bug, a gap, an idea): `--status "Needs triage"`, the board entry;
  Auto Triage takes it from there. Use `Draft` only for an item that is still incomplete.
- **Read a ticket**: `pdo ext pm tache show CORE-12` then `pdo ext pm commentaire list CORE-12`.
- **List tickets**: `pdo ext pm tache list --backlog CORE --status "Full auto"` (agent-ready) or
  `--status "Needs triage"` (to triage), or `--vue <Vue>`.
- **Comment**: `pdo ext pm tache comment CORE-12 -` and a heredoc.
- **Blocking edges**: `pdo ext pm tache block CORE-13 --by CORE-12` (the native Relation « Blocked by »).
- **Change stage**: `pdo ext pm tache update CORE-12 --status "In progress" | "In review" | Done`.
- **Wontfix**: comment why, then `pdo ext pm tache delete CORE-12` (to the Corbeille).

## Spec and parent story

- `/to-spec` writes the spec as a **sub-page of the story**:
  `pdo ext pm page create "Spec : <titre>" --parent CORE-8 --body-file spec.md`.
- `/to-tickets` creates the tickets, then adds each one to the story's Relation `tasks`
  (`pdo ext pm tache update CORE-8 --set "tasks=CORE-9,CORE-10,…"`) and comments the list on the story.
- In a ticket body, cite the story and the spec by their ID / Lien de page (`[[CORE-8]]`); outside
  `pm` (PR, artefact), write the ID **and** its deep link (`lien` of `--json`).

## Closing: no `Closes #N`

A merge closes nothing by itself. The node that validates a ticket sets it to **Done** once its
merge is **on the remote** (`main` pushed, or the integration branch). The story is set to **Done**
when the integration branch is merged into `main`.

## External reports (GitHub)

GitHub issues of `Loulen/prompt-driven-orchestrator` are reserved for **people outside Ippon**.

- **Entry point: the « Report a bug » window** (CORE-304; Ctrl+K › Report a bug…, or Settings ›
  Diagnostics). Its destination `github` opens a prefilled issue on the `Bug report` form
  (`.github/ISSUE_TEMPLATE/bug_report.yml`, label `needs-triage`). An insider picks the `pm`
  destination « Backlog CORE » in « Send to » instead, which files a Tâche in `pm`.
- An external issue **stays on GitHub**, carried by its author (often with their own PR). Read it
  with `gh issue view <number> --comments`; triage it with the GitHub labels
  (`docs/agents/triage-labels.md` › GitHub).
- **When Ippon takes it over**: create a Tâche in `Needs triage` whose body ends with the issue
  URL, then close the issue `not planned` with a neutral comment (« Repris dans le backlog interne
  du core ») that names neither `pm`, nor the instance, nor a `CORE-nn`. The link is one-way: the
  Tâche points to the issue, never the reverse.

## Extensions live elsewhere

A ticket that only concerns an extension or `pdo-dist` goes to the extensions' Backlogs (`PM`,
`IAM`), implemented on the Distribution's repository, `Loulen/acogni-driver` (formerly
`pdo-extensions`; that name is now the public repository of the open source extensions, see
`docs/reference/extension-release.md`). A seam the extension API lacks is a `CORE` story (`type=metier`, grilled into tickets):
the extension ticket is blocked by it (`tache block PM-17 --by CORE-1`) until the core tag that
ships it is pinned in `acogni-driver`.
