---
level: patch
---

- A sandboxed Run whose image cannot start the `pdo` of the machine (typically a `pdo` built from source on a Linux newer than the image) now fails while its sandbox is prepared, instead of leaving its node running for ever. The Info tab names the missing glibc version, or the system or architecture mismatch, and says what to do: install a published version of `pdo`, or choose a compatible image in the staging profile, then launch a new Run.
