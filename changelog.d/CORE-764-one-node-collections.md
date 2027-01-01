---
level: minor
---

- **Breaking**: a pipeline with a collection of several nodes is now refused at launch, and the
  message names the collection and its nodes: a collection holds one node. Before, only its first
  node ran, and the Run ended up waiting for a person. Such a pipeline is refused even when its
  list would be empty. The editor still opens it, and a Run already in progress goes on.
