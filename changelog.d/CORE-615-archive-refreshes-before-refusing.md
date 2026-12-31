---
level: patch
---

- Archiving a Run whose pull request was merged on the remote after the last fetch is no longer
  refused with "archiving would lose work". Before it refuses work as not merged, PDO fetches the
  repository once (10 seconds at most, with the credentials of the person archiving, else the
  daemon's) and checks every Run it would archive again. `pdo run archive --dry-run`,
  `pdo run retry` and `pdo reap` do the same, so a dry run may refresh the remote-tracking refs.
- When the remote cannot be read, the refusal stays and says how old it is, in the command line and
  in the archive dialog: "Could not refresh from the remote (...). Verdict as of the last fetch, ...".
