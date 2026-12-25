---
level: patch
---

- An agent's terminal keeps at least 12 rows, however short its panel: the area scrolls instead,
  starting from the agent's input box, and the wheel reaches the rows above. A short terminal hid
  that box, and the messages sent from the Conversation were then refused as if a dialog were open.
