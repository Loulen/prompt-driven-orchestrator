---
level: patch
---

- Terminal: text typed or pasted after scrolling up takes the terminal back to the end and reaches
  the agent whole, instead of being lost or cut. Replies sent from the Conversation do too.
- Chat view: Interrupt reaches the agent, whether its terminal is scrolled up or not, and says so
  when it could not.
