---
level: minor
---

- **Breaking**: a pipeline that holds a node of the old type `switch` or `loop` is now refused at
  launch, and the message names the node and says how to write it today. Before, a `switch` started
  the nodes of every branch, and a `loop` could leave its Run running for good. The editor still
  opens such a pipeline, and a Run already in progress goes on. "Retry all" now checks the pipeline
  before it archives the original Run, which stays in place when the launch is refused.
