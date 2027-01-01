---
level: minor
---

- In the panel of a node, an input that may never come asks "If it never comes": "Start without it",
  as before, or "Skip this node", which writes `required: true` on that input. The question shows only
  where it changes something: the node has another input, and this one comes by a conditional edge or
  from a node that may be skipped. The Config of a followed Run shows its inputs and that choice too,
  read-only, and "Edit for this run" changes it for the laps to come.
- The panel of a skipped node names the input that never came, the branch not taken and the value its
  condition read. The Chat view says the same.
- Declaring an input on an agent or script node no longer removes the edges of its other inputs, and
  a new wire no longer lands on an input the node is skipped without. Renaming an output keeps what the
  nodes after it say of that input.
- `required: true` is now read on every input of an edge that carries several outputs.
- The node library keeps `required`, and its star says when it differs.
