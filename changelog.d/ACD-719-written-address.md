---
level: minor
api: minor
---

- Extension contract 1.14: a `GitOperation` says the address of the repository as it is written (`address.written`), apart from what the git settings of the machine rewrite it into (`address.effective`, when it differs), and those of the other remotes and submodules the same gesture reaches (`other_addresses`). It holds for a fetch, a push and a clone, a Source de skills included. `url` keeps its meaning.
- When an extension gives variables, the git of the daemon is given the written address for the push and the fetch of a Run on a provided Runner, so that they can undo a rewriting. Without any, the settings of the machine apply as before.
- Adding a repository by its URL recognizes its clone, on disk or still running, by every address the git settings of the machine lead to the same place, instead of refusing its folder.
- Adding a repository by its URL while a clone from another address runs into the same folder is refused, instead of answering with that clone.
- **Breaking**: a provided Runner clones the address as it is written, no longer the one the git settings (`url.<base>.insteadOf`) of the daemon's machine give. A Runner that cannot reach the written address needs the same settings on its own machine.
