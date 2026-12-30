---
level: minor
api: minor
---

- **Each remote of a repository is read with its own git identity.** PDO asked for a single identity, that of `origin`, so a second remote on another host failed and the message named the first one. Each remote is now fetched on its own, side by side with the others, under the same 20 s limit for all of them.
- In a repository with several remotes, New Run and the Run's Info tab name each remote that could not be read, with its host (`unread_remotes` in `POST /repos/fetch` and `GET /runs/{id}`). The Run starts all the same when its branch comes from another remote.
- In a repository with several remotes, New Run also offers the branches of a remote that share the name of a local branch tracking another one: a local `main` that tracks `origin/main` no longer hides `second/main`.
- **Breaking**: in a repository with several remotes, a Run or a Trigger's fire whose branch comes from a remote that could not be read is refused (`409 run_refused`) with the remote's address, its host and the remedy, instead of starting from the last known state. A remote branch chosen by name in such a repository is fetched before the cut. A repository with a single remote behaves as before.
- Extension contract 1.10: `git_env` is asked once per remote for the `fetch` and `trigger_fetch` operations, with the URL of that remote, instead of once for `origin`.
