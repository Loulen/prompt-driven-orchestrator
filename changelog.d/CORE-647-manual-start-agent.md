---
level: patch
---

- A node started by hand (the Start button, or the Pipeline Manager's `start_node`) runs on the agent chosen for it, as when the pipeline starts it: harness, model, effort and skills, with the images and files of the Run in its prompt. It used to ignore that choice and to receive no skill.
- **Behavior change**: starting a node by hand on a harness that is not installed is now refused, with the reason. The node used to start on the instance's default harness (`claude` unless changed).
- Several starts of the same node sent at the same moment launch it once: the late ones answer that it is already running. Each of them used to be recorded, and the Run counted sessions that did not exist.
