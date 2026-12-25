---
level: patch
---

- The durations of a node whose Runner was lost and came back with its session are right again: the node panel and Stats, Performance both count from the node's first start and keep the time it waited for you before the loss. Past Runs are corrected too, so the medians of a past period can move.
- In Stats, Performance, the Active duration of a node that waited for you no longer reads one second away from the node panel: it is Total minus Waiting, in whole seconds, in both places.
- A finished node's duration no longer reads one second less on its canvas card, in Chat mode and in a bug report than in its panel and in Stats, Performance: all of them round to the second.
