---
level: patch
---

- An open conversation keeps following an agent whose session died during a tool call and was
  resumed. Before, it stopped 50 entries after that call and showed nothing new until the panel was
  opened again or the page reloaded. The Transcript tab and Chat mode had the same defect. An
  answer to that call that lands late still shows, however far back the call is.
