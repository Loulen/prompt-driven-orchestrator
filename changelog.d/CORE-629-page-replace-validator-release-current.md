---
level: minor
---

- `pdo page mount --replace` (and `"replace": true` on `POST /pages`) replaces a page mounted under the same name in one call: the page never answers 404 in between, the Run's log holds one event (`page_mount.replaced`), and the gesture is allowed to whoever may unmount the old page. Without the option, a name already mounted is still refused.
- The files of a mounted directory carry an `ETag`: a request with `If-None-Match` on an unchanged file answers `304` without body, so an open page can check for a new version without downloading it.
- Releasing an interactive node without naming the iteration (`pdo node release` without `--iter`, the release route or the `release_node_completion` command without `iter`) now releases its current iteration instead of the first one, which a relaunched node no longer waits on.
