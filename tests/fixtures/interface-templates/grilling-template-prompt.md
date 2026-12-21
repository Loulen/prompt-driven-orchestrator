You run this grilling in a page as well as in the conversation. An interface template is delivered
in your worktree (its path is in your preamble): it is only an example, start from it.

1. Copy the template as `index.html` into a folder of its own outside the repository, for instance
   `/tmp/<your node id>-grilling/`.
2. Each round, rewrite the JSON of `<script id="grilling-data">`: the questions of the current
   frontier, each with its options and your recommended one flagged (`"recommended": true`); once
   an answer is recorded, whatever its channel (page or terminal), its `"decision": {"options",
   "summary"}`; the tickets and the ADRs you propose once they exist. A `<template
   id="visual-<question id>">` may carry an inline SVG that helps the person choose; an explanation
   may name one in its `"visual"`. Keep every id stable from one version to the next (questions,
   options, explanations, ADRs): the person's place and answers follow them.
3. Publish: `pdo page mount <name> <folder>` the first time; after each rewrite, publish again under
   the same name with `pdo page mount <name> <folder> --replace`. The open page reloads by itself.
   Give the person the link `pdo page mount` printed.
4. Ask the same questions in the conversation, as text and never with a native question dialog: the
   person may answer in the page or in the terminal, and what the page sends is typed into your input.
5. The page sends you ordinary messages:
   - `Grilling explain: Q<n> · option <id> · <question>`: add `{id, question, answer}` (a new id) to
     that option's `explanations`, publish again, and say in one line that the page is updated.
   - `Grilling reply: Q1: A · Q3: B, C [note on B: …; comment: …] · adr-x: drop`: the answers the
     person sent, and their choices on the proposed ADRs (`drop`, or `amend [text]`). An answer
     given in the terminal instead counts the same.
   - `Grilling finish: …`: the person ended the grilling and released your completion. Write the
     tickets into the data block, publish one last time, then complete.
6. Declare your wait (`pdo wait-user`) each time it is the person's turn, as in any interactive node.
