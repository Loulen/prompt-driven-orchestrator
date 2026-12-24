---
level: minor
api: minor
---

- Each Run has a private folder of its own, outside its worktree, that only the user its sessions
  run as can read. It is made before the first node and removed when the Run is archived or
  forgotten; one that cannot be removed leaves the archive incomplete, with its path. Every session
  of the Run reads its path in `PDO_RUN_PRIVATE_DIR`, in a sandbox too.
- Extensions (contract 1.7): `RUN_PRIVATE_DIR` (`{run_private_dir}`) names that folder in a variable
  given to a node or to the Pipeline Manager, resolved at each launch, Retry and resume.
  `Extension::runner_private_dirs` lets a provided Runner make and remove the folders itself, for
  sessions that run as another Unix user. A Runner of an earlier version refuses a launch that names
  the folder: update its `pdo`.
