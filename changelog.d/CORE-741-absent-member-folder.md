---
level: patch
---

- `pdo project member add`, like adding a repository to a Project in the UI, now refuses a path that
  is not a folder on the daemon's machine (`no such folder on the daemon's machine: <path>`, exit 1,
  a 400 over HTTP). The Project kept a repository no Run could use. A script that adds a path before
  creating its folder must now create the folder first.
- Settings > Projects: in a window about 1280 px wide, the list of Projects now goes above the
  repositories, whose paths were cut to a few letters and whose "Repository" head ran under "Role".
