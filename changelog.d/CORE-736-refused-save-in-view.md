---
level: patch
---

- "Edit project" scrolls to the reason when it refuses a Save, a variable or a local folder: with
  many repositories or on a small screen, the message could stay out of view.
- Saving a project that was deleted elsewhere says "no such project" instead of blaming a proxy: the
  project routes answer an unknown project with `{"error": "no such project"}`, no longer plain text.
