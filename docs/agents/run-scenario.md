# Driving PDO during an agentic test

The **agentic test** layer (ADR-0004, apex of the pyramid) has an agent drive the **real running
app** through a user journey and raise **findings**. This file is the PDO-specific playbook: how to
drive the UI and probe the side-effects the UI doesn't show. It is tech-specific on purpose — the
generic concept and format are elsewhere:

- **Runner:** the `/agentic-tests` skill (mode selection, gates).
- **Format & rules:** [`SCENARIO-FORMAT.md`](../../.claude/skills/agentic-tests/SCENARIO-FORMAT.md).
- **What to run:**
  - **Happy Paths (HP)** — `docs/test-scenarios/HP-*.md` (curated, permanent, ≤ 3).
  - **Feature Paths (FP)** — in the sub-issue's "Acceptance criteria → Feature Path" section
    (throwaway, no file).

> There is no per-scenario PASS/FAIL JSON verdict anymore. A run produces **findings** (blocking or
> not); the agent qualifies severity, and a blocking finding fails the gate (see `SCENARIO-FORMAT.md`
> and `git-flow`).

## 1. Start a demo daemon

Never drive the user's daemon (its port, `~/.pdo`, its tmux sessions): a journey runs on a **demo
daemon** it starts itself, from the branch under test, and stops at the end. No daemon is assumed
to be running.

```bash
make demo-daemon PORT=6491             # this branch's `pdo daemon`
make demo-daemon PORT=6491 TEST_EXT=1  # the demo daemon of the test extension instead
make demo-daemon PORT=6491 BIND=0.0.0.0 # a journey with a sandboxed Run
make demo-daemon PORT=6491 DEFAULT_SOURCES=1 # keep the binary's Sources par défaut (reads the network)
```

Without `TEST_EXT`, the demo daemon is the **vanilla core**: this repository's binary with no
extension loaded, the product published as PDO. It lists no Source d'extensions
(`PDO_EXTENSION_DEFAULT_SOURCES=off`) unless `DEFAULT_SOURCES=1` keeps the binary's Sources par
défaut, for a journey on a fresh instance's Marketplace. The Happy Paths are played on it
(`docs/test-scenarios/README.md` § « The core alone »).

Pick a free port between 6400 and 6999 (another agent may be testing at the same time); the
user's ports (5172, 5272, 6160, 6172…) and the caller's own daemon are refused, and so are the
ports the browsers block (in that range: 6566, 6665 to 6669, 6679, 6697). The command:

- builds the branch's `pdo` (`cargo build`, incremental: a few seconds when nothing changed), so
  the binary is never older than the branch; a port taken during that build is refused, and
  the folder of the demo that took it is kept;
- creates a fresh `HOME` under `/tmp/pdo-demo-<port>/home` (any previous one on that port is wiped)
  and runs the daemon from `~/.pdo/app` there, so its event log, pipelines, profiles and skill bank
  start empty;
- builds its environment from yours, minus every `PDO_*` (a node's `PDO_PORT`, `PDO_TOKEN`,
  `PDO_NODE_ID`: the demo daemon is never in nested mode), `TMUX` and `TMUX_PANE`, and the service
  manager's `INVOCATION_ID`, `JOURNAL_STREAM`, `NOTIFY_SOCKET` (it is not a supervised service); it sets `PDO_PORT`,
  `PDO_BIND=127.0.0.1`, `PDO_UPDATE_CHECK=off`, `PDO_PRICE_SYNC=off`, and keeps `RUSTUP_HOME`,
  `CARGO_HOME` and `COREPACK_HOME` on the real toolchains. A sandboxed Run's nodes call the daemon
  from their container through the host gateway, which a loopback daemon does not answer (their
  `pdo complete` fails): `BIND=0.0.0.0` makes it listen on every interface for the journey;
- **copies** the harnesses' auth files (`~/.claude/.credentials.json` and the account block of
  `~/.claude.json`, `~/.pi/agent/auth.json` and `models.json` (its custom providers),
  `~/.local/share/opencode/auth.json`, and the logged-in user of `~/.copilot/config.json`) into the demo `HOME`, with `/tmp` marked trusted for `claude`
  and `copilot` (put the journey's target repos there); your own config folders are never linked
  nor written. A harness with no auth on this machine (no file to copy, e.g. opencode never logged
  in) is not staged: a journey that runs it fails on a **precondition**, not a product bug.
  The copies are taken once: when your own `claude` refreshes its login during a long journey, the
  demo's token is retired and its nodes read « Login expired » (in a sandbox, the node stays
  `running` and silent). Run `make demo-daemon-resync PORT=<port>` to copy your current logins in
  again, then relaunch the node; that is an environment step, not a product finding.
  The variables `claude` reads a login from (`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`,
  `CLAUDE_CODE_OAUTH_TOKEN`) pass through as they are; a host that sets them **empty** in its
  agents' commands gives the demo no login. With neither a credentials file nor a filled variable,
  the start prints a warning: every `claude` node will read « Not logged in », a precondition
  again;
- writes the pidfile `/tmp/pdo-demo-<port>/daemon.pid`, waits for the daemon to answer, then prints
  `PDO_DAEMON_URL=…`, `PDO=…` (the branch's `pdo`, not the one on your `PATH`) and a ready command.

`TEST_EXT=1` starts `crates/pdo/tests/demo_daemon.rs` (the test extension, its routes under
`/ext/test/…`, `pdo ext test echo`). It takes `BIND` too, and its containers get the branch's `pdo`,
so a sandboxed Run completes there as on the bare daemon. Its knobs are `PDO_*` variables, so they are never inherited:
pass them explicitly with `DEMO_ENV='PDO_TEST_INTEROP=1 PDO_TEST_EXTENSION_REFUSE=none'`.
Its pipeline library is not the bare daemon's: see § 3, **Filesystem**.
`DEMO_ENV` works for the bare daemon too; it may not set `HOME`, `PATH`, `PDO_PORT`, `PDO_BIND`,
`PDO_TOKEN`, `PDO_NODE_ID`, `PDO_DAEMON_NO_CLEANUP`, `TMUX` or `TMUX_PANE`.

An **installed extension** (CORE-452) is played on the same demo daemon: `make example-extension
DIR=/tmp/<dir>` builds the test extension through the extension kit into `/tmp/<dir>/extension`, then
`pdo ext install --file /tmp/<dir>` (or Settings › Extensions › Installed › Install from a file) runs
it in its own process. `pdo ext list` shows its state and pid, `pdo ext restart <id>` and
`pdo ext remove <id>` play the other gestures, and `/ext/<id>/…` answers `502 extension_unavailable`
while its process is down (kill the pid `pdo ext list --json` gives to play it).
Since CORE-455 it also uses the Host (`POST /ext/test/runs` creates a Run through it), runs its
CLI (`pdo ext test echo hi`) and brings its skill into the Banque de skills. Two interop peers
play the Appel entre Extensions: `make example-extension DIR=/tmp/<a> EXAMPLE=peer_extension PEER=a`
and the same with `PEER=b`, both installed, then `POST /ext/a/call` with `{"callee": "b",
"name": "who", "payload": {}}` answers what `b` learned of its caller.

A journey on a **provided Runner** (CORE-388) adds `DEMO_ENV='PDO_DEMO_RUNNER=/tmp/<dir>'`: the test
extension then assigns every Run whose target repo has an `origin` (a local bare repo is enough) to
its Runner `test-runner`, a `pdo runner` child process cloning under `/tmp/<dir>/runner-root` with
the demo `HOME`. Kill that child (`pgrep -f runner_child`) to play a lost Runner, its machine gone:
the provider stops the tmux sessions it left; the relaunch goes to the embedded Runner (or to a second provided Runner `test-runner-b` when `DEMO_ENV` also sets
`PDO_DEMO_RUNNERS=2`). To play a
cut link instead (frames dropped both ways, the link kept open, then back),
`POST /ext/test/runners/test-runner/cut` with `{"cut": true}`, then `{"cut": false}`.
To play a Runner **presumed lost** while it lives on (its `pdo runner` process, its tmux sessions
and its agents keep running, CORE-501), `POST /ext/test/runners/test-runner/presume-lost`: its nodes
turn Interrupted. The core has no silence timeout of its own, so freezing the child (`SIGSTOP`) does
not lose it: only this route (the provider's verdict) does. Add `PDO_DEMO_RUNNER_RELAUNCH=same` to
`DEMO_ENV` to send the relaunch (Retry, Restart, `pdo node recover`) back to `test-runner` instead of
the embedded Runner (a killed child then leaves its sessions, which the `pdo runner` started again
stops as inherited), or `PDO_DEMO_RUNNER_RELAUNCH=test-runner-b` to send it to a second Runner (its
own `pdo runner` process, its own tmux socket, cloning under `runner-root/test-runner-b`).
`PUT /ext/test/runners/relaunch` with `{"to": "test-runner-b"}` or `{"to": null}` (the embedded
Runner) changes where the next relaunch goes while the demo runs (CORE-528);
`{"resume_to": "test-runner-b"}` where the next Reprise of a Run set aside goes, `null` for the Runner
it left (CORE-737).
To set a session of an extension aside (CORE-745), open it at `#/ext/test/topbar/end/hosted` in an empty folder
or a copy of a repository: the list there sets it aside, says how far its resume went and resumes it
with an answer or without (`POST /ext/test/sessions/<key>/resume` with `{"answer"?}`).
`POST /ext/test/runners/relaunch-node` with `{"run_id": "<run>", "node_id": "<node>"}` relaunches a
node lost with its Runner as the provider does, without a person: it answers
`{"ok": true, "mechanism": "Resumed"|"Restarted"}`, or the refusal (`error`, `message`), once the
relaunch is over.
`GET /ext/test/runners/requests` lists every Affectation asked, with its `relaunch_of` and `actor`. To play
a Runner presumed lost that **comes back** (CORE-502), add `PDO_DEMO_RUNNER_RELINK=signal`: freeze
the child (`kill -STOP`), `POST …/presume-lost`, then thaw it (`kill -CONT`); its process links
again, the provider signals it (`runner_place_freed`) and the core gets it back with no gesture.
Without it, `POST /ext/test/runners/place-freed` has the core reach the Runner again. The status
bar's Capacité gauge needs no Runner process: `PUT /ext/test/runners/capacity` with a
`RunnerCapacity` as JSON (`{"busy": 2, "places": 5, "waiting": 0, "lost": 0, "link":
"#/ext/test/settings/page", "runners": [{"name": "r1", "state": "Connected", "tone": "done",
"busy": 2, "places": 3}]}`) shows it and signals the change, `null` brings the sessions back. Why a
waiting Run waits, as `POST /runs` and `pdo run create` give it: `PUT /ext/test/runners/wait-reason`
with a `WaitReason` as JSON (`{"reason": "Only one Runner carries it.", "remedy": "Save a token in
your Profile.", "link": "#/profile"}`, `remedy` and `link` optional) for every Run that waits from
then on, `null` for none, `{"panic": true}` for a provider that panics; pair it with `PUT
/ext/test/runners` `{"answer": "wait"}`, whose own `reason` and `remedy` word a refusal, not a wait. With a
second Runner, two `pdo runner` children run (`pgrep -f runner_child`): each one's `--name` is in
its `PDO_TEST_RUNNER_ARGS` (`/proc/<pid>/environ`). The Runner's node sessions live on its own tmux
socket, not the demo daemon's, under its own `TMUX_TMPDIR`, `/tmp/<dir>/tmux` (`/tmp/pdo-tmux-<hash>` for a
`<dir>` too deep for a socket's path), never beside the user's servers: `ls /tmp/<dir>/tmux/tmux-$(id -u)/` lists the sockets, then
`TMUX_TMPDIR=/tmp/<dir>/tmux tmux -L <socket> ls`. A `pdo runner` stops the sessions a previous one
left under its root on every `pdo-*` socket of its `TMUX_TMPDIR` (ADR-0133), and the provider stops
the servers of its Runners there: so neither ever reaches the user's live Runner or daemon. To be
safer still, `export TMUX_TMPDIR=$(mktemp -d)` in the shell that starts the demo daemon also keeps
its own socket `pdo-<port>` away from the user's: then reach it with `TMUX_TMPDIR=<that dir> tmux -L
pdo-<port>`, and run `make demo-daemon-stop` with that same `TMUX_TMPDIR`.

Drive it with the printed `PDO=` binary and `PDO_DAEMON_URL=`. Inside a PDO node, drop the node's
own variables, every `PDO_*`, so the CLI does not act as the node of another daemon (the printed
« Drive it » line already unsets each of them by name):

```bash
env $(env | grep -o '^PDO_[A-Za-z0-9_]*' | sed 's/^/-u /') PDO_DAEMON_URL=http://127.0.0.1:6491 \
  <PDO> run list
curl -fs http://127.0.0.1:6491/runs          # the daemon answers JSON
```

The Runs it launches open their tmux sessions on the socket `pdo-<port>`
(`tmux -L pdo-6491 ls`), never on your default tmux server. Open `http://127.0.0.1:<port>` in the
browser for a UI journey; the status bar shows the daemon **connected**.

A **sandboxed** Run's container calls the daemon at `host.docker.internal:<port>` (the docker
bridge), which a loopback-only daemon refuses: its node can't `pdo complete` and stays running.
Start the demo daemon with `BIND=0.0.0.0` (or `BIND_ALL=1`) for any journey that runs a sandbox. It then listens on
your network too: stop it as soon as the journey ends.

With a **rootless Docker** (`docker info` lists `rootless`), `BIND` is not enough: the host gateway is
Docker's own network, not the machine, and the preparation fails with « cannot reach the PDO daemon ».
Relay the port for the journey, from a `--network host` container listening on `172.17.0.1:<port>` to
`<the machine's address>:<port>`. The container's user cannot write in the target repo either: open
its rights (`chmod -R a+rwX <repo>`, again once the Run made its worktree). Both are the machine's
limits, not product findings.

If a precondition the journey lists isn't met, that's a **finding**: report it, don't try to "fix"
the setup.

## 2. Drive the browser

UI-first. Use the **Chrome DevTools MCP** server when available
(`mcp__plugin_chrome-devtools-mcp_chrome-devtools__*`); fall back to **Playwright MCP**
(`mcp__plugin_playwright_playwright__browser_*`), or the `playwright-cli` skill from a shell — all
expose roughly the same primitives:

- `navigate_page` — open `http://127.0.0.1:<port>` (the demo daemon's)
- `take_snapshot` (semantic DOM) and `take_screenshot` (visual evidence)
- `click`, `fill`, `type_text`, `press_key` — interaction
- `wait_for` — for specific text or selectors
- `list_console_messages` — surface JS errors that must not be silent

Capture a screenshot at each non-trivial transition and reference it in your findings.

**Select data by characteristics** (filters, badges, status), not hard-coded ids. If no data
satisfies the journey's conditions, that's a legitimate finding — not an excuse to bypass the UI.
Before raising a *data* finding, retry on another instance of the same kind.

## 3. Validate side-effects outside the browser

The point of this layer is that the UI alone doesn't tell the full story — verify what the user
*thinks happened*:

- **tmux sessions**: `tmux -L pdo-<port> capture-pane -p -t pdo-<run_id>-<node_id>-iter-<n>`. The session-name
  pattern is fixed; confirm it shows the expected program (e.g. `claude` running, not a bare shell
  that exited). The staged config trusts `/tmp`, but `claude` does **not** carry that trust into a
  Run: in a git worktree it checks trust on the repository's root only, without walking up to `/tmp`
  (checked on Claude Code 2.1.316). So the **first** `claude` launch on each target repo lands on
  the trust dialog, « Trust this repository? » (« Trust this folder? » at a repository's root or
  outside one, « Quick safety check » in older versions), and the node shows « Awaiting you »; once
  accepted, the repo's later Runs pass. Read the pane first: the cursor sits on « ❯ No, exit » by
  default. Pick « Yes, I trust this repository » (or « folder ») with
  `tmux -L pdo-<port> send-keys -t <session> Down`, then `… send-keys -t <session> Enter` (a bare
  Enter exits `claude`, and the node fails with `harness_dialog_exit`). `copilot`'s equivalent is
  **not** a step to drive: the staged config trusts `/tmp`, and for a repo elsewhere approve its
  root once, outside the journey; it cascades to every node sub-worktree (`docs/reference/harnesses.md`
  § Prerequisites). A `copilot` pane parked on it means the prerequisite was never met.
- **Filesystem** (read with `cat` / Read):
  - Pipelines: the instance library `/tmp/pdo-demo-<port>/home/.pdo/pipelines/<name>.yaml`, with
    the sidecar `<name>.prompts/<node>.md`. With `TEST_EXT=1` the demo daemon is a test binary: it
    reads them from `$PDO_DEMO_ROOT/.pdo/pipelines`, that is
    `/tmp/pdo-demo-<port>/home/.pdo/app/.pdo/pipelines/` (`crates/pdo/tests/demo_daemon.rs`), not
    from `$HOME`. Pipelines belong to the instance: a YAML in a target repo's `.pdo/pipelines/` is
    not listed. Seed one with `pdo pipeline create <name>` then
    `pdo pipeline save <id> <file> --prompt <node>=<file>` (it lands in the right place on either
    daemon), or author it in the UI
  - Run artifacts: `.pdo/runs/<run_id>/worktree/.pdo/artifacts/...`
- **Pipeline assistant**: the toolbar's agent glyph on a pipeline canvas opens the support agent's
  window pre-filled with `/pipeline-doctor source pipeline : <name> question : `; the agent edits
  the shared draft with `pdo pipeline draft show|save` (no version). There is no library assistant
  session and no `/sessions/libassist/*` route any more (404).
- **Daemon state**: `curl http://127.0.0.1:<port>/runs/<run_id>` for the projected run state (incl.
  `sessions_spawned`, `started_at`/`completed_at`, `loc`), and `/runs/<run_id>/events` for the full
  event log.
- **Event log DB** (rare, forensic): `sqlite3 /tmp/pdo-demo-<port>/home/.pdo/app/.pdo/pdo.db "SELECT * FROM events WHERE run_id =
  '<run_id>' ORDER BY id"`.

## 4. Report findings

For each journey, report `✅ / ❌ <id> — <title>`, the failing steps with evidence (one observation
per line, screenshot/snapshot refs), then a consolidated **Findings** section:

```
## Findings
- [blocking] …
- [non-blocking] …
```

Rules: a single failed assertion ⇒ the journey fails (don't half-pass); raise **all** findings,
blocking or not, qualifying severity.

## 5. Cleanup

If the journey started a Run, archive it first (`cleanup_run` reaps its sessions and its worktree,
which live in the target repo, not under `/tmp/pdo-demo-<port>`), and delete any pipeline the agent
seeded in a repo:

```bash
curl -X POST http://127.0.0.1:<port>/runs/<run_id>/commands \
  -H 'content-type: application/json' -d '{"kind":"cleanup_run","force":true}'
```

`force` because a journey's Run often holds commits nothing merged: without it, the archive is
refused `409 work_not_retained`.

Then stop the demo daemon you started, whatever the outcome of the journey:

```bash
make demo-daemon-stop PORT=6491          # KEEP=1 keeps /tmp/pdo-demo-6491 (its daemon.log)
```

It kills the pid of the pidfile, runs
`tmux -L pdo-<port> kill-server` without `TMUX`, stops what still runs under the demo `HOME`,
wipes the copied auth files and removes `/tmp/pdo-demo-<port>`. It refuses, and stops nothing, on a
port without a pidfile, one of the user's ports, or a pidfile whose live pid does not run under the
demo `HOME` (a recycled pid). Never `pkill`, `killall` or `tmux kill-server` without `-L`: they
reach the user's daemon and sessions.

Skip the stop only if the journey explicitly asks to leave state behind for human inspection.

## Reference paths

- Happy Paths: `docs/test-scenarios/HP-*.md` (inventory: `docs/test-scenarios/README.md`)
- Layer rationale: `docs/adr/0004-testing-strategy.md`
