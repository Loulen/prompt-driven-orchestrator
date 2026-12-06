---
name: pdo-components
description: Explain something to the person reading your PDO node — a comparison, a list of records, numbers — with an injected component (a fenced `openui` block) instead of hard-to-read text, and publish it as a live artifact too.
skill_version: 1
---

# Explaining with components

The person following your node often reads it on a phone or skims it. To explain
something to them, prefer an **injected component** to a wall of text. It is a
guidance, never a requirement: plain text stays fine for a short answer.

## Write one

In your message, add a fenced block tagged `openui`. Inside, one statement per
line, `name = Component(args…)`, and the last one is `root`:

````
```openui
root = Table(["Name", "Score"], [["Ada", 10], ["Lin", 9]], "Results")
```
````

PDO renders it as the component. You write **no HTML and no JavaScript**: only
the components below exist, and a block that is invalid, partial or unknown is
shown as the text you wrote. Keep the text around the block short.

## Components

- `Table(columns, rows, title?)`: `columns` is a list of strings, `rows` a list
  of lists of strings or numbers, in column order. The reader can sort by a
  column. Use it to compare items or list records.

Strings are in double quotes; escape an inner quote as `\"`.

## Publish it as a live artifact too

The same component is also shown in the Run view for the people who work in
Canvas mode. Write the same fenced block to a Markdown file in your `live/`
folder, for example `live/results.md`, and rewrite the file when the data
changes.
