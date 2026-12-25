---
level: patch
---

- The browser tests no longer fail on a stacked pull request, or when main moves during the job: Playwright no longer makes the clone shallow, and the Diff tab test compares a Run with the commit it was cut from.
