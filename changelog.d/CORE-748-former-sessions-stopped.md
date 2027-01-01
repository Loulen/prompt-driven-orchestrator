---
level: minor
---

- **Breaking**: at its first start after the update, the daemon stops the sessions an earlier version left open: those the
  extensions opened, at work or waiting, and the support agents. Let an agent finish before you update. Each session of
  an extension stays, ended, with its key, its Project, its configuration, its zoom and who started it: relaunch it and
  it opens as a Run, with a new conversation, and a page that shows it follows it there. A shell can only be forgotten.
- What those sessions left without use on the disk is removed: the folders under `~/.pdo/hosted/` that no session has,
  and the instructions and skills PDO wrote under `~/.pdo/support/`. The files an agent or a person left there stay.
- No session of an agent runs outside a Run any more. The Runs, their shells and the sessions of another daemon are not
  touched, and the next starts stop nothing.
