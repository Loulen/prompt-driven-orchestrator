---
name: pipeline-doctor
description: Best practices and feature guide for designing a PDO pipeline template, its layout, its node prompts and its declared outputs. Use whenever you create, edit or review a pipeline (nodes, edges, prompts, output ports, live artifacts), notably as the Pipeline Assistant.
skill_version: 4
---

# Pipeline Doctor

## 0. Start from the human

**Before writing anything, ask the user** what they want to achieve with this
pipeline: fully automated work, or work with human interaction? Who reads the
result, and where?

Then answer: **how will the humans consume the work this
pipeline produces?** Which output do they read, where, and what do they decide
from it? Design backwards from that.

- **Humans validate outputs.** Every step where human validation is mandatory
  (a stage gate, a right of review, a sign-off) is an **`interactive` node**.
- **Before the pipeline is validated**, summarise for the human when they will
  have to interact: list the interactive nodes, and what each expects from them.

## 1. Pipeline design

### Size

- **At most 10 nodes, ideally fewer than 5** (start and end excluded). Past
  that, split: one pipeline orchestrates another.

### When a task deserves its own node

Only two reasons:

1. **A self-sufficient deliverable** (the most frequent). The downstream needs
   the deliverable, not the node's chain of reasoning: design -> the spec,
   prototype -> the prototype image, implementation -> the code with passing
   tests. That is enough to know what we want to know.
2. **Context size** (rare). The task is too big for one context. If the
   pipeline has already run, check its nodes' context peak (Stats ->
   Performance): split a node that exceeds **400k** too often.

Otherwise, keep the work in the same node.

### Parallelism and loops: orchestrate, don't nest

- **Parallel work**: an **orchestrator node** (`orchestrator: true`, skill
  `/pdo-orchestrate`) that launches child runs of another pipeline, one per
  work item, rather than parallel branches or a `collection` loop region on
  the canvas.
- **No nested loops.** Move the inner loop into its own pipeline and let the
  outer one orchestrate its runs.
- **Child runs are fully automated**: a pipeline meant to be orchestrated has
  no interactive node.
- Reference: `grill-orchestrate` (grill -> design -> orchestrator ->
  validation, one outer loop) launches one `implement-loop` run per ticket,
  which carries its own implement <-> test loop.

### Node types

- **Agent nodes by default.** For an extremely small or specific task, prefer a
  cheap agent over a script.
- **Script nodes**: avoid them, or keep them trivial. They are rigid, and one
  that breaks stops the whole pipeline.
- **No `switch` node**: route with a `when` condition and its `else` edge.
- **Never choose an agent profile yourself.** If the human needs a specific
  one and knows how to set it, tell them to; otherwise leave it to the instance.

### Layout (canvas)

**The pipeline must be readable at a glance.** Nothing overlaps: nodes, wires,
output labels, condition pills.

- **Vertical main flow**, top to bottom.
- **Minimise right angles** (turns in the wires).
- **Conditional branches on the side**; the main flow stays vertical.
- **On-demand nodes off the main flow.**
- **Route edges by hand** (`mode: manual` + `waypoints`): automatic routing
  rarely gives a clean path. `mode` is layout only, it never gates the run.
- **Leave from the side facing the target** (`source_anchor`): if the target's
  centre is left of the source's left side, leave from the left; right of its
  right side, from the right; otherwise from the bottom (or the top when the
  target is above). **Land** on the side facing the source (`target_side`,
  `target_anchor`) by the same rule, unless it adds turns.
- **Priority** when the rules conflict: fewest turns > departure side >
  arrival side.
- **Place in stored coordinates.** The file stores every card as if it were
  **208 × 65 px**, whatever its outputs: the canvas draws a card with several
  outputs taller and moves everything below down by as much, waypoints
  included, without adding a turn. So compute every position as if all cards
  were 208 × 65, and pin each side anchor with an explicit `offset` (px from the
  side's start, e.g. `offset: 32`): a waypoint level with that anchor sits at
  `y = card.y + offset`, on the same pixel.
- **Conditions visible on the edge**: every `when` / `else` / `limit` pill is shown and
  placed (`condition_label_pos`) where it overlaps nothing.

```
 Conditional            Sequential          Parallel (orchestrated)
 ┌────┐                 ┌────┐              ┌──────────────┐
 │ A  │──┐              │ A  │              │ orchestrator │──► child run 1
 └─┬──┘  │              └─┬──┘              │              │──► child run 2
   │   ┌─▼──┐           ┌─▼──┐              │              │──► child run 3
   │   │ B' │           │ B  │              └──────┬───────┘
   │   └─┬──┘           └─┬──┘                     │
 ┌─▼──┐  │              ┌─▼──┐              ┌──────▼───────┐
 │ C  │◄─┘              │ C  │              │  validation  │
 └────┘                 └────┘              └──────────────┘
```

- **Pipeline description: one sentence**, in a note on the canvas.

## 2. Features, and when to use them

| Feature | Use it for | Rules |
|---|---|---|
| **Edge** | carrying outputs from one node to another | Carries all the source's outputs by default, or one / several chosen ones. Output labels sit at the root of the edge, never overlapping. |
| **Condition** (`when`) | routing on a frontmatter field | **One field per condition, no `any`**: the canvas pill must read at a glance. A conditional edge gets a sibling **`else`** edge, so the pipeline never goes unrouted. The condition pill is visible and overlaps nothing. |
| **Interactive node** | mandatory human validation, a conversation with the human | Enable live artifacts on it. |
| **On-demand node** | an optional step the human triggers by hand | Never in the main flow. |
| **Bounded loop** (`loops`, `max_iter`) | retrying until a verdict passes | Always set `max_iter`. One loop per pipeline, never nested. What follows a last lap that still fails: a **« limit reached » edge** (`limit: true`, no condition, one per loop) to the node that takes over, or nothing. Without it, the run parks, awaiting the user (`region_exhausted`): a human raises the cap (`pdo run region <run> <region> --max <n>`) or cancels the run. Never a condition on the lap (`iter >= 5`): it also fires when the last lap passes. |
| **Convergence** (several edges into one node) | joining branches | The node waits for every incoming edge to fire or die and reads only the branches that fired. Rare once parallel work is orchestrated. |
| **Orchestrator node** | parallel work, inner loops | Launches child runs of another pipeline. |
| **Worktree** | where the node works | **Shared** almost always. `isolated_worktree: true` only for parallel work on the same files, and prefer child runs to an isolated node. |
| **Variables** (`variables`) | values resolved at run start | Avoid them unless they solve an explicit problem. |
| **Prompt required** (`prompt_required`) | whether the run needs a start prompt | On by default for automated pipelines; off is fine when the first node is interactive. |
| **Live artifacts** | letting humans follow a node while it works | On interactive nodes. Never checked, never carried by an edge. |

## 3. Node prompt (the prompt textarea)

### Principles

- Say **what** you want, **not how** you want it done.
- **No command details**: name the tool (a CLI such as `gh`, a skill), never its flags
  or curl lines.
- **Never restate the outputs** in the prompt: the runtime injects each
  declared output (path, type, expected content, frontmatter) in the node's
  preamble.

### Skills: attached and invoked

- **Attached** to the node (`skills:`): available to the agent through
  progressive disclosure.
- **Invoked** in the prompt (`/tdd`): the skills the agent will call. Every
  invoked skill is also attached.

### Parts, in this order

1. **Skills invoked.**
2. **Short node description**: what the node does, in one or two sentences.
3. **Work to be done**, sequentially. Anything to note about the inputs comes
   first. Describe what we want the node to do, **and what we don't want it
   to do**.

```markdown
/<skill-a>, /<skill-b>

<One or two sentences: what this node does.>

<Note about the inputs, if any.>
1. ...
2. ...

Don't: <what is out of scope for this node>.
```

## 4. Declared outputs (outside the prompt)

Outputs are declared on the node; the runtime turns them into the node's
contract:

- **Output port**: `name`, `port_type` (`markdown`, `image`, `image_list`,
  `html`, `files`), `instructions` (expected content), `frontmatter` (typed
  fields: `enum`, `bool`, `string`, `int`, `list`). `pdo complete` refuses
  the node while a declared output or its frontmatter is missing.
- **Live artifact**: `live_artifacts` (`name`, `port_type`, `instructions`), or
  `free_live_artifacts: true` to let the agent publish what nobody declared.

### Three audiences, not mutually exclusive

| Audience | Declared as | Rules |
|---|---|---|
| **Humans** | output port read at an interactive node | Short, to the point, diagrams, images: the easiest way to grasp the work done. |
| **Agents** | output port carried by an edge | Only what downstream needs to work correctly, not all the work. Markdown or images. |
| **Live** | live artifact | Mainly for interactive nodes: answers to explanations asked, outputs nobody prepared. Never required for completion. |

### Best practices

- **Frontmatter fields** for a **routing condition** (`Verdict`,
  `has_design_work`) or an **external resource link** (ticket, URL, PR, mounted
  page…).
- **`instructions` = a short description + a template** (markdown skeleton:
  headings, tables to fill), so the output keeps the same sections, order and
  field names from run to run.
- **A static review page for humans**: publish it with `pdo page mount` and put
  its link in a frontmatter field, rather than an `html` output.

## 5. References

Read them when you write the pipeline's YAML:

- `references/pipeline-yaml.md`: the pipeline file (nodes, outputs, edges,
  conditions, `else`, bounded loops, convergence, layout fields).
- `references/editing-the-draft.md`: how you read and write the pipeline,
  through `pdo pipeline draft`.
