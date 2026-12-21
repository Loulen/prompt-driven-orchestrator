---
level: minor
---

- An interactive node that carries an interface template receives it when it starts: the file is
  copied into the Run's artifacts (never committed, delivered to a provided Runner too), its path
  is named in one line of the preamble, and the "Template usage prompt" follows the node's prompt
  when it holds text. A Run keeps the template and usage prompt of its launch, and a node keeps
  the file its start received, even when it resumes.
