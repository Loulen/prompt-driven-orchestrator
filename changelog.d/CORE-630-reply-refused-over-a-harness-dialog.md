---
level: minor
---

- **Behavior change**: a Reply is no longer sent while a dialog of the agent's harness (a permission request, a menu) holds its terminal in place of the input box: its Enter could pick the dialog's default option unseen. Nothing is sent, the text is kept, and the Reply box offers to open the terminal; the route refuses it with `409 harness_dialog_on_screen`, for a mounted page to say the same. A native question on screen, a harness without an input profile and a terminal another poste drives keep the previous behavior.
