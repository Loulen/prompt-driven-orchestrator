---
level: minor
api: minor
---

- **The Runs list can show the sessions the extensions open**: they stay out of it by default, and the new filter
  "Sessions" shows them among the Runs, or alone. A session's row says what opened it in place of a pipeline, a moon
  marks one set aside, and the ones without a project go under "No project". Archive one once it is ended.
- **A session has a page of its own**: its terminal in the center, and at the right what opened it (with the way back
  to it), its repository and its branch, its Runner, who started it, its cost, its live artifacts and its events.
  Set aside, it shows its last screen, and an answer under it resumes it.
- **Stats: the sessions' cost is apart**, at the foot of Cost, by what opened them. No other figure counts them: not
  the cost of the pipelines, nor the success rate, the durations or Performance.
- `pdo run list --sessions` adds the sessions, `--sessions=only` lists them alone; `GET /runs` takes
  `sessions=hidden|shown|only`. Without it, no list, search, inbox or count has them. The places taken and the queue
  count them, as before.
- The terminal of a session that ended closes by itself with tmux 3.8 too: it stayed open.
- Extension API: contract 1.16. `OpenSession::titled` names a session for people, and `OpenSession::opened_from` says
  what opened it (`SessionOrigin`: its kind, its name, its link). An extension of an earlier version opens its sessions
  without change: they read as opened from the extension.
