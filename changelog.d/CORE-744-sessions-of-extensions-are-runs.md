---
level: minor
api: minor
---

- **The sessions an extension opens take a place like a Run**: they go to the Runner a Run would go to, and with no
  place free they wait for one, say why, and start by themselves. Before, they always ran on the machine of the daemon,
  and a full instance refused them. Their page, their gestures and their key are the same; their terminal says it
  waits for them to start, then opens by itself.
- **They work where the extension chooses**: a folder of the machine, by default the main repository of their Project,
  where PDO writes nothing (no file, no hook, no branch, no worktree); a copy of a repository on a branch of its own; or
  an empty folder.
- **Breaking**: under an imposed Sandbox, or when the Runs go to provided Runners, no folder of the machine is given to them: a
  path is refused with its reason, and the repository of the Project becomes a copy of it. Before, they opened there all
  the same.
- **A question their agent asks in its harness's own dialog** makes them wait for you, with the question; choosing the
  answer with the arrow keys lifts the wait, Escape keeps it. Before, only `pdo wait-user` did.
- **Breaking**: an extension no longer opens nor relaunches a shell, it is refused with its reason.
- A session an older version opened is a Run once it is relaunched.
- A Runner whose `pdo` is too old for a session is not chosen for it. Update the `pdo` of your Runners.
- Extension API: contract 1.13. `HostedFolder::RepositoryCopy`, `HostedFolder::Empty` and `HostedFolder::Unset`, the
  new default; `Host::hosted_path_refused` says in advance why no path may be chosen; `HostedSession` carries `waiting`,
  `question_hooks` and `run_id`; `AssignmentRequest::session` tells a provider of Runners that it places a session. An
  extension of an earlier version opens its sessions without change.
