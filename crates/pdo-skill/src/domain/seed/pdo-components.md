---
name: pdo-components
description: Explain something to the person reading your PDO node — a comparison, a list of records, numbers, a flow — with an injected component written in a live artifact (a Markdown file of your `live/` folder) instead of hard-to-read text.
skill_version: 4
---

# Explaining with components

The person following your node often reads it on a phone or skims it. To explain
something to them, prefer an **injected component** to a wall of text. It is a
guidance, never a requirement: plain text stays fine for a short answer.

## Write one in a live artifact

Write the component to a Markdown file of your `live/` folder, for example
`live/results.md`, as a fenced block tagged `openui`. Inside, one statement per
line, `name = Component(args…)`, and the last one is `root`:

````
```openui
root = Table(["Name", "Score"], [["Ada", 10], ["Lin", 9]], "Results")
```
````

The file is the only place you write it. PDO shows the component in the
conversation where you wrote the file, and in the Run view. Do not repeat it in
your message: say in one sentence what it shows. When the data changes, rewrite
the same file: the component updates in place. One file per component.

You write **no HTML and no JavaScript**: only the components below exist, and a
block that is invalid, partial or unknown is shown as the text you wrote.

## Components

- `Table(columns, rows, title?)`: `columns` is a list of strings, `rows` a list
  of lists of strings or numbers, in column order. The reader can sort it.
- `Chart(kind, labels, series, title?)`: `kind` is `"bar"`, `"line"`, `"pie"`
  or `"scatter"`; `series` a list of `{name, values}`, one value per label.
  At most 6 series, and 7 slices in a pie: above that, no chart is drawn.
- `Architecture(nodes, edges?, groups?, title?)`: a diagram laid out for you.
  `nodes`: `{id, title, description?, status?, group?}`; `edges`:
  `{from, to, label?}`; `groups`: `{id, title, parent?}`.
- `Form(fields, title?, submitLabel?)`: `fields` is a list of
  `{name, label, type, options?, multiple?, required?}`, `type` one of `"text"`,
  `"choice"` (from `options`) or `"check"` (yes/no). The answer comes back as
  the person's next message, `Form reply: name: value · name: value`. Ask a few
  precise questions with it, then read the reply and carry on.

Strings are in double quotes; escape an inner quote as `\"`.
