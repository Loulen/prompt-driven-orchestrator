---
level: minor
api: minor
---

- **A Run without a repository goes where the others go**: assigned like any other Run, it can run on a provided Runner,
  wait for a place, or be refused with its reason. Before, it always stayed on the machine of the daemon. Its inputs,
  attached files, artifacts and live artifacts follow it there.
- **Set aside, it resumes on another Runner too**: its conversation follows, its folder does not. Its agents read at their
  launch that what matters goes in their live artifacts, and at the resume that their folder is empty. Back on the Runner
  it left, it finds its files. The page and `pdo run create` say so too: such a Run is never announced as cloned, nor its
  files as back when they are not.
- **A session resumed on another Runner reads its new paths**: its working directory, and where the inputs, outputs and
  live artifacts its prompt named are now. Before, it could write its outputs at the path of the Runner it left, and its
  completion was refused.
- A Run archived while it lives, after it moved to another Runner, is cleaned up at once on both Runners.
- **Under an imposed Sandbox**, a Run without a repository goes in a Sandbox on the machine of the daemon; one that chose
  "Off" waits for a provided Runner and starts there, where it used to wait forever.
- A Runner whose `pdo` is too old for a Run without a repository is not chosen for it, and the Run that waits for that
  reason says so. Update the `pdo` of your Runners.
- Extension API: contract 1.11. The Affectation says that the Run has no repository
  (`AssignmentRequest::without_repository`) and which Runners cannot carry it, with why (`AssignmentRequest::unfit`).
