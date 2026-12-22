---
level: minor
---

- An interactive agent node takes an interface template: the "Template" button beside its
  Interactive toggle uploads an HTML page (at most 1 MB) the agent starts from to write its own
  page, with a "Template usage prompt" telling it what to do with it. The template is replaced,
  downloaded and removed from its menu, read only in a Run, and follows the pipeline through
  versions, restore, duplicate, export and import. `pdo pipeline template show|set|remove|prompt`
  does the same from the command line.
