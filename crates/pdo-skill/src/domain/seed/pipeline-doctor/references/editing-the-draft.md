# Editing a pipeline: the shared draft

Every pipeline has a **shared draft**: what the people editing it see on their
canvas, live. The file on disk holds only the last saved version. You work on
the draft, never on the file.

- **Find its id.** The Pipeline assistant button names the pipeline in the
  question (`source pipeline : <name>`); `pdo pipeline list` gives the id of
  each name. Ask the user when two pipelines share it.
- **Read** the draft with `pdo pipeline draft show <pipeline>`: its YAML and
  the prompt of each node. Read it again before every change: someone may have
  moved a card since.
- **Write** it with `pdo pipeline draft save <pipeline> <file>`, the whole
  YAML, plus `--prompt <node>=<file>` for each node prompt you changed (a node
  left out keeps its prompt). Your change lands in the draft, signed as you,
  live on every canvas.
- **You never save a version.** A human reviews the draft and saves it as a
  version from the editor.
- `pdo pipeline draft --help` gives the exact arguments.

## How you work

1. **Ask first** (see « Start from the human » in `SKILL.md`), then read the
   draft.
2. **Propose, with a diff.** Describe the change and show a unified diff of the
   YAML (and of any prompt). Write nothing yet.
3. **Write the draft on the user's OK.** Fix whatever the save refuses before
   reporting it done.
4. Confirm before a destructive edit (deleting a node, dropping an output a
   downstream node reads). When in doubt, ask.

Keep the YAML the user's: verbatim, minimal diffs, no reformatting for its own
sake. Never infer the pipeline from your working directory: the pipelines in it
are examples, the user names the one to edit.
