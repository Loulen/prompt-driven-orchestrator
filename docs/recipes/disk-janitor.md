# Recipe — unattended disk janitor (#128 Track A, #480)

**Problem.** Every Run forks one or more git worktrees under `.pdo/runs/<run-id>/`.
A worktree of a JS repo carries a full `node_modules` (~1 GB); an isolated
node recompiles into its own `target/`. A machine that fires Triggers around the
clock accumulates terminal-Run residue and slows daemon startup (recursive inotify
watch setup over the accumulated checkouts).

**Why the runtime does not just delete them.** Deleting a `pdo/run-<id>` branch is
**irreversible** and destroys the run's only copy of its work — the same effect
class as merge/PR. **ADR-0012(a)** forbids the *runtime* from originating any
durable action: *« le runtime ne déclenche jamais d'action durable de lui-même »*.
So PDO does **not** auto-cleanup (`CONTEXT.md`: « Pas d'auto-cleanup, jamais »).
The fix keeps the **origin** of the deletion in a **pipeline** (versioned,
auditable), exactly where ADR-0012 says autonomy belongs — and fires it
unattended via a cron Trigger.

**What is already gone when the janitor runs.** The build caches of a terminal Run
are purged by the runtime itself at the terminal transition (CONTEXT.md § *Purge des
caches*, ADR draft « le runtime purge les caches de build d'un Run terminé »): every
directory of its worktree, sub-worktrees and secondary snapshots that carries a valid
`CACHEDIR.TAG` (Cargo's `target/`, for one). That is the one exception to ADR-0012(a):
it destroys nothing a build does not redo, and leaves the branch, the worktree and the
outputs in place. So a reapable Run weighs its checkout, not its build; the janitor
reclaims the rest. For a Run that is **not** terminal but no longer building
(`awaiting_user`, `paused`), purge its caches by hand: `pdo run purge-caches <run-id>`
(or `{"kind":"purge_caches"}` on `POST /runs/<id>/commands`; refused on a `running`
Run).

Two pieces, **both now shipped as tracked artifacts** (they used to be prose here;
#480 built them):

1. **`GET /runs/reapable`** — the runtime *surfaces* candidates (read-only, never
   deletes). Lists every **terminal, non-`archived`** Run whose worktree(s) are
   still on disk. (`crates/pdo-run/src/application/list/reapable.rs`.)
2. **The `disk-janitor` pipeline + a cron Trigger** — a one-node **`script`**
   pipeline (`.pdo/pipelines/disk-janitor.yaml` + its `.prompts/reap.md` body) runs
   `pdo reap`, which applies a graded-TTL policy and reclaims each match via the
   existing `cleanup_run` command. The Trigger fires it on a schedule so the
   residue is handled even when nobody is watching.

Why a `script` node + Rust and **not** the earlier agent + `python3` sketch:
the sandbox image ships **neither `jq` nor `python3`**, so a bash/JSON prompt is
dead on arrival there; and an `agent` node spends an LLM turn on a purely
mechanical task and is non-deterministic. A `script` node running deterministic
Rust (`pdo reap`) is testable end-to-end in CI with **zero stubbing** (ADR-0017),
and the policy itself is a pure, unit-tested function (`reap_policy`).

---

## 1. The surfacing endpoint

```bash
curl -s "$PDO_DAEMON_URL/runs/reapable"          # fast: no sizes
curl -s "$PDO_DAEMON_URL/runs/reapable?size=true" # walks each tree for bytes
```

Each entry:

| field | meaning |
|-------|---------|
| `run_id` | the Run |
| `pipeline_name` | which pipeline produced it |
| `status` | `completed` \| `failed` \| `halted` \| `skipped` (read-only surfacing does **not** pre-filter — the policy below decides) |
| `completed_at` | ISO timestamp of the terminal transition |
| `age_secs` | seconds since `completed_at`, computed server-side (the policy applies its TTL against this) |
| `worktree_present` | always `true` on a listed entry |
| `effective_repo` | repo the worktree lives under |
| `approx_disk_bytes` | only with `?size=true` (opt-in; walks the tree) |

Live runs (`running`/`awaiting_user`/`paused`) and already-`archived` runs
**never** appear.

---

## 2. `pdo reap` — the mechanical half

```bash
pdo reap --dry-run     # show the plan, delete nothing
pdo reap --count       # print just the count of policy matches (for a guard)
pdo reap               # reclaim: archive each match via cleanup_run
```

`pdo reap` lists `GET /runs/reapable?size=true`, runs the pure `reap_policy`
over it, and (unless `--count`/`--dry-run`) archives each selected Run with
`POST /runs/{id}/commands {"kind":"cleanup_run"}`. It talks to
`$PDO_DAEMON_URL` (injected into every node session; falls back to the built-in
default — set it explicitly for manual/prod use, e.g. `http://localhost:6160`).

**Cascade (#815).** `cleanup_run` archives the run **and its terminated
descendants** (children, grandchildren, …, resolved by `parent_run_id`),
grandchildren first, through the same teardown path — so archiving a parent
reclaims its children's worktrees and run dirs too. Already-archived descendants
are skipped silently. A **live** descendant (running / awaiting-user / paused) is
never archived by the cascade: the request is refused with `409` and a
`live_children` list, and nothing is touched — stop the child first. The `200`
body lists the `archived_children`. For `pdo reap` this means a reaped parent may
take along terminal children younger than their own TTL (they belong to it), and a
parent whose subtree still runs stays listed until it settles.

**Work not retained.** Before touching anything, `cleanup_run` checks that the work
of the run and of every descendant it archives is retained (CONTEXT.md, *Travail
retenu*): no commit since the fork, or merged into its source, or held by another
branch; and no uncommitted file, nor anything the clone of a provided Runner holds
unpushed. Otherwise it answers `409 work_not_retained` with, by run and repository,
the commits and files that would be lost; a provided Runner that cannot be reached
refuses it too (`runner_unreachable`). Before it refuses commits as `not_integrated`, it
fetches their repository (10 s at most) and checks the whole cascade again, so a PR merged on
the remote since the last fetch is reclaimed; when the fetch fails, the refusal's `detail`
says so with the date of the last one. `pdo reap` never
forces: it skips such a run and lists it at the end of its output; read the detail
with `pdo run archive --dry-run <id>`, archive it with `pdo run archive --force <id>`
once you know what goes.

**Graded TTL policy** (`reap_policy::ReapPolicy`, all overridable):

| category | default TTL | flag | rationale |
|----------|-------------|------|-----------|
| `completed` | 24 h | `--ttl-hours` | pure residue |
| `failed` / `halted` / `skipped` | 72 h | `--terminal-ttl-hours` | post-mortem evidence — held longer, but **bounded** (excluding it outright leaks those worktrees forever) |
| the janitor's own `disk-janitor` Runs | 1 h | *(built-in)* | an hourly cron leaves one completed janitor Run per fire; a short self-TTL stops them (and their `__manager__` sessions) piling toward the ~30-session tmux collapse |

Reclaims are ordered **biggest-first** and issued within a **wall-clock budget**
(`--budget-secs`, default 40 s). `cleanup_run` answers once the Runs are archived and
tears them down in the background (at most 4 at a time, resumed at the daemon's next boot
if it stops meanwhile), so a reclaim is quick; the budget still bounds a long list, since a
`script` node is killed at `SCRIPT_TIMEOUT_SECS` (60 s): past the budget the
janitor stops starting new reclaims and **still exits 0**, leaving the rest for the
next fire (a remote that never answers costs 10 s per unmerged run, and the runs are taken
one by one: four large ones can use up the default budget and defer all the others) — because a *failed* janitor Run leaves its own worktree behind, which a
`completed`-only policy would never reclaim (monotone residue). Only a total
inability to *list* is fatal (a silent no-op forever is worse than a visible
failure). A `200` is not taken as proof: `pdo reap` re-lists afterwards and reports
how many reclaims are **confirmed gone**.

Under disk pressure, tighten from the Trigger without touching code:
`pdo reap --ttl-hours 1`.

To see *where* the disk goes before deciding, `pdo disk` (`GET /disk/health`)
lists each filesystem of the Runs with its level (`ok`, `warn`, `critical`) and
every non-archived Run, live ones included, largest first, with the part of its
build caches. A guard can gate on the level: `[ "$(pdo disk --json | jq -r .level)" != ok ]`.

---

## 3. The cron Trigger (unattended) — an ops step

The pipeline reaches prod only through the tracked repo, and a live daemon must be
told to run it. Both are **out-of-Run, human** steps (a node cannot `make update`
the prod daemon nor create a Trigger against it safely):

```bash
# 1. Deploy: pull the tracked pipeline + prompt into the prod checkout, restart.
#    (make update = git pull --ff-only in ~/.pdo/app; do it yourself, not from a Run.)
make update

# 2. Create the Trigger. A guard keeps a quiet machine from spawning empty Runs:
#    it fires (exit 0) only when at least one Run currently matches the policy.
curl -s -X POST "$PDO_DAEMON_URL/triggers" \
  -H 'content-type: application/json' \
  -d '{
    "name": "disk-janitor (hourly)",
    "pipeline_id": "disk-janitor",
    "target_repo": "<abs path to the target repo>",
    "cron": "0 * * * *",
    "overlap_policy": "skip",
    "guard_command": "[ \"$(pdo reap --count)\" -gt 0 ]"
  }'
```

- `cron: "0 * * * *"` — hourly (the scheduler minimum is effectively hourly).
- `overlap_policy: "skip"` — never start a second janitor Run while one is live.
- `target_repo` — **required** since 1.3.0 (a `POST /triggers` without it is a 400).
- `guard_command` — `pdo reap --count` prints the number of policy matches; the
  guard fires only when it is `> 0`, so a quiet machine spawns no empty Runs.

---

## 4. Doctrine & safety notes

- **The runtime never deletes.** `GET /runs/reapable` is read-only; the deletion's
  *origin* is the pipeline/CLI calling `cleanup_run` — the ADR-0012-blessed shape.
  Pinned by the `reaper_never_deletes_worktree` test.
- **The janitor cannot delete itself.** Its own in-flight Run is `running`, so it
  never appears on `/runs/reapable`. The self-TTL only ever touches its *past*,
  terminal Runs.
- **Evidence is held, not hoarded.** `failed`/`halted`/`skipped` worktrees are
  post-mortem evidence, kept on the longer `--terminal-ttl-hours`; `cleanup_run`
  removes the run dir (pane snapshots) but preserves the event log (the Run flips
  to `archived` and stays queryable via `GET /runs/<id>`).
- **`git worktree remove --force`** will yank a worktree a shell is `cwd`-inside.
  A days-scale TTL makes this a non-issue in practice.
- **Manual run, any time:** `pdo reap` (or `pdo reap --dry-run`) works by hand
  without a Trigger.

---

## 5. Out of scope here (tracked separately)

The disk-fill *incidents* (`.pdo/runs` spiking to tens of GB) are dominated by
`target/` directories. A terminal Run loses them at its terminal transition (see
the top of this recipe); what remains is the `target/` directories inside **live** Runs — one per isolated sub-worktree, at
the same commit — which are **never** reapable by construction (`is_terminal()`).
The janitor closes the *terminal-Run residue* leak and removes the human from that
loop; it does **not** shrink a running build's footprint. Sharing a cargo build
cache across sub-worktrees (a `CARGO_TARGET_DIR`) is the lever there — tracked as
its own issue (#518), not addressed by this recipe.

Further responsiveness refinements considered and deferred (the graded TTL +
`--ttl-hours` override is sufficient for the residue this addresses):
a `df`-based pressure gauge that shortens the TTL as the disk fills, and firing on
the Run-completion event rather than a cron so a large completed Run is reclaimed
minutes (not up to an hour) after it finishes.
