---
level: minor
api: minor
---

- A provided Runner declares the versions of the harnesses installed on its machine (runner
  contract revision 10): at the opening of its link, then each time one changes, probed every
  `--harness-probe-ms` (10 minutes by default) and before each node, without restarting `pdo
  runner`. An extension reads them, with those of the daemon's machine, through the new
  `Host::harness_versions`; a Runner of an earlier build declares none and is simply absent.
