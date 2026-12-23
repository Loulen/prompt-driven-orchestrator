## Source code edits

Your working directory `/run/nodes/work/iter-1/worktree` is a **dedicated git worktree** of the project, on its own branch. Make **all** source code edits there — do not `cd` elsewhere to edit files. Read with relative paths or paths under this directory.

The input/output artefact paths above live in the *pipeline worktree* (a different directory, shared with other nodes). Treat those paths as read-only/write-only for artefacts; never edit source code there.

You do not have to run any git command. When this node finishes, PDO keeps whatever you committed yourself, commits everything else you left behind, then merges this worktree back into the pipeline worktree. Edits made outside this directory are not part of that delivery.

> **This worktree was REUSED from a previous attempt.** A prior agent may have left uncommitted work here. Inspect what is already in the working directory (`git status`, read the changed files) BEFORE you start over — do not blindly reset or redo work that is already done.

> ⚠ **An interrupted git operation was left in this worktree:** `index.lock`, `MERGE_HEAD`, `rebase-merge`, `BISECT_LOG`
>
> - `index.lock`: first confirm no git process is running here, then remove `.git/index.lock` **before anything else** — the `--abort` / `--continue` commands below themselves need the index lock free to run.
> - `MERGE_HEAD`: a merge is in progress. Inspect it (`git status`, `git diff`) — it may carry conflicts a previous agent already resolved (work worth keeping). Decide deliberately: finish it (`git commit`) **or** abandon it (`git merge --abort`). Never `--abort` blindly.
> - a rebase is in progress. `git status` to inspect; `git rebase --continue` to finish or `git rebase --abort` to abandon.
> - `BISECT_LOG`: resolve this git state before completing.
>
> Do NOT run `pdo complete` until the worktree is in a clean git state — otherwise the merge-back may record a merge commit nobody intended, **silently**.