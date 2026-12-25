---
level: patch
---

- With a Homebrew install, an update that is undone no longer turns the `bin/pdo` link into a plain file: PDO can still update itself, and `brew upgrade` works again. Before, PDO said "Install method not detected" and `brew upgrade` failed while `pdo` stayed at the old version. An install already in that state is not repaired by itself: run `brew unlink pdo && brew link --overwrite pdo` once, then restart the daemon. The update that brings this fix still runs the previous rollback.
- An undone update now replaces the binary with a new file instead of writing into the one in place, whatever the install method.
