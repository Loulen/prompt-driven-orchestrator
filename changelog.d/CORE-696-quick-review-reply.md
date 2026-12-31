---
level: patch
---

- A manager that answers a review comment as soon as it starts is no longer refused with "unknown review comment": its reply waits until the comment is recorded, five seconds at most. A reply to an id nobody is sending is still refused at once.
