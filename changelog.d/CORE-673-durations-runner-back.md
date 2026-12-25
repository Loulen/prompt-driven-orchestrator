---
level: patch
---

- The durations of a node whose Runner was lost and came back with its session are right again: the node panel and Stats, Performance both count from the node's first start and keep the time it waited for you before the loss. Past Runs are corrected too, so the medians of a past period can move.
- In Stats, Performance, the Active duration of a node that waited for you no longer reads one second away from the node panel: it is Total minus Waiting, in whole seconds, in both places.
- A finished node's or Run's duration no longer reads one second less than in Stats, Performance: the canvas card, Chat mode, the Run's Info tab, the child Runs of the Orchestration tab and a bug report all round to the second.
- In Chat mode, the band that opens a node's section always shows the whole duration: when it lacks room, the start and end times shorten first, then the node's name, each in full on hover.
