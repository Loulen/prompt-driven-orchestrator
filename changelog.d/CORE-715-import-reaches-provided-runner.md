---
level: patch
---

- A file imported into a running node (dropped on its terminal, or `pdo node attach`) now reaches
  the Runner its session works on when an extension provides it, at the path the import window
  gives. The window shows the text for the agent only once the file is there. If the Runner cannot
  be reached or does not take the files, the import is refused with the cause and nothing is kept;
  a file over 8 MB, which the link to such a Runner does not carry, is refused by name before
  anything is written. Nothing changes for a node that runs on the daemon's machine.
