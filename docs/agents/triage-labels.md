# Triage Labels

The skills speak in terms of five canonical triage roles. They map to two places:

- **`pm`** (internal items): everything an agent or Ippon carries lives in `pm`, Backlog `CORE`
  (`docs/agents/business-backlog.md`). There the roles are **statuses of the CORE board**, not labels.
- **GitHub** (external issues only): the issues of `Loulen/prompt-driven-orchestrator` filed by
  people outside Ippon (`docs/agents/issue-tracker.md` › External reports). There the roles are
  GitHub labels.

## `pm` (internal items)

The Backlog has **no `type` Property**. What tells two Tâches apart is who they are for, and the
Property **`assigned`** records it (see the Backlog's AI instructions, `pdo ext pm backlog show CORE`):

- a **task for human consideration** (a business story): a person reads, decides or validates it.
- an **agent working task** (a technical ticket): created by an agent in its own autonomous work,
  assigned to `agent:agent`. A spec is not a Tâche: it is a sub-page of its story.

**Who writes the technical tickets.** Only `/to-tickets`, at the end of a grilling (story →
`/grill-with-docs` → `/to-spec` → `/to-tickets`). Everything else that enters a Backlog (a gap, a
bug, a feature an extension needs, a missing seam, even when written by an agent with a technical
title) is a business story: it is grilled (alone or in a batch) before it becomes tickets.

| Canonical role    | In `pm`, Backlog CORE                       | Meaning                                                        |
| ----------------- | ------------------------------------------- | -------------------------------------------------------------- |
| `needs-triage`    | Status `Needs triage`                       | The board entry; the « Auto Triage » automatisation runs on it |
| `needs-info`      | Status `Draft` + a Commentaire              | The comment says what is missing                               |
| `ready-for-agent` | Assigned `agent:agent`, Status `In progress` | An agent working task; `Full auto` is humans only             |
| `ready-for-human` | Status `To grill` + a Commentaire           | A grilling with the maintainer comes first                     |
| `wontfix`         | a Commentaire, then the Corbeille           | `pdo ext pm tache delete <ID>` after saying why                |

When a skill says « apply the `ready-for-agent` label », create the Tâche with
`--set "assigned=agent:agent"` and `--status "In progress"`; an agent never puts a Tâche in
`Full auto`. A role with no mapping is never created as a Property option: write it
in a comment instead.

Two board specifics:

- **`Auto candidate`** is Auto Triage's proposal (implementable without a grilling), waiting for
  the maintainer, who alone moves it to `Full auto` or `To grill`.
- **`dojo`** (`Candidate` / `Ouvert`): `Candidate` is proposed at triage for an ungrilled `S` or
  `M` item (criteria in the Backlog's AI instructions, `pdo ext pm backlog show CORE`). It is
  **never set on an `Auto candidate` or `Full auto` item**, so an agent working task is never a
  dojo item. Only a person sets `Ouvert`.

## GitHub (external issues only)

The GitHub labels are the canonical names as is: `needs-triage`, `needs-info`, `ready-for-agent`,
`ready-for-human`, `wontfix`, plus the categories `bug` and `enhancement`. They apply **only** to
issues of `Loulen/prompt-driven-orchestrator` filed by outside people, never to represent internal
work. `needs-triage` comes from the `Bug report` form (`.github/ISSUE_TEMPLATE/bug_report.yml`).
An issue Ippon takes over leaves GitHub for a Tâche in `Needs triage` (`docs/agents/issue-tracker.md`
› External reports).
