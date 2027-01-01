---
level: minor
---

- `pdo project member add <project> <path or URL>` also takes the URL of a repository: the daemon
  clones it into its clones folder, as Settings > Projects does, the command shows the progress,
  prints the path of the clone and adds it to the Project, or gives the whole cause of a failure.
  Ctrl+C cancels the clone and leaves nothing behind.
- A clone cancelled (from the command or with Cancel), and a clone, a fetch or a check of a remote
  that runs out of time, no longer leave `git` processes waiting for a host that does not answer.
