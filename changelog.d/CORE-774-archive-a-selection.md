---
level: minor
---

- "Archive" replaces "Cleanup" in the bar of the selected Runs, with the number of Runs it takes beside its icon. It takes the finished Runs of the selection, with their finished child runs; its tooltip says the child runs it includes and the Runs it leaves (live ones, those with a live child run). A live Run is never stopped any more. "Delete" on selected Runs does the same.
- Nothing is asked first and nothing blocks the screen: the rows wait, the button counts ("2/6"), and one message says the end, with the reason of a failure. The Runs taken leave the selection at the click; one that failed or was refused comes back selected.
- One dialog opens at the end, on the Runs whose work would be lost only, with "Archive anyway (2)". While you type, a message waits instead ("4 runs archived, 1 would lose work"), with "Review".
- A parent and its child runs selected together no longer end on "run is already archived". The status bar shows one operation for the whole archive.
