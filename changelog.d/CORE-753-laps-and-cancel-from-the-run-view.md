---
level: minor
---

- A Run that waits on a loop out of laps, or closed by hand, says so in its Info tab: which loop, how
  many laps it used, what the last lap ended on and the exits it did not follow. "Add laps...",
  "Continue to ..." and "Cancel run" act on it from there, from the loop on the canvas and from the
  loop's panel; they replace "Route from manager". A notification names what started, what the exit
  waits for, or why nothing started. Such a Run opens on its Info tab.
- The panel of a bounded loop gives it laps from its first lap on. The badge of a loop of one node
  opens that panel.
- "Cancel run" is in the menu of every live Run in the Runs list: it stops its agents and keeps its
  working folder, and Reopen starts again from there.
- A number of laps raised in "Edit for this run" starts the next lap of a loop out of laps. Laps
  given to a loop whose cap was lowered under its lap count from that lap.
- `GET /runs/{id}` carries `awaiting_verdict`: the fields the exits of that loop read, as its last lap
  wrote them.
