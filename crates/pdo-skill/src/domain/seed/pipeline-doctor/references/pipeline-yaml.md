# The pipeline file (YAML)

A pipeline is one YAML document. Each node's prompt is a separate Markdown
file, read and written with the draft (see `editing-the-draft.md`).

```yaml
name: feature-with-review        # display name
version: "1.0"
variables:                        # optional; $name references, resolved at run start
  max_iter: 3
prompt_required: false            # optional; absent = the run needs a start prompt
nodes: [ ... ]
edges: [ ... ]
loops: [ ... ]                    # optional; bounded loop regions
notes: [ ... ]                    # optional; inert canvas notes
```

## Nodes

```yaml
nodes:
  - id: implement                 # stable slug, unique in the pipeline
    name: implementer             # display label
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
        port_type: markdown       # markdown (default) | image | image_list | html | files
        instructions: |           # what the output holds: a short description + a template
          ...
        frontmatter:              # optional typed fields the node must emit
          Verdict:
            type: enum            # enum | bool | string | int | list
            allowed: [Pass, Fail, Minor_changes]
    view: { x: 320, y: 173 }      # canvas position, top-left corner of the card
```

**Types** (`type:`):

- `start`: the entry; its output carries the user prompt. One per pipeline.
- `end`: the terminal sink. One per pipeline.
- `agent`: runs an agent on its prompt. The default work node.
- `script`: author-written bash instead of an agent. Avoid it (see `SKILL.md`).
- `switch`: exists, but do not use it: route with `when` and `else`.

**Options of an `agent`** (all `false` when absent):

- `interactive: true`: a human converses with the node and validates it.
- `orchestrator: true`: the node launches child runs of another pipeline and
  cannot complete while they run. Attach and invoke `/pdo-orchestrate`.
- `on_demand: true`: the run never launches nor skips it; the user's ▶ does.
  Also allowed on a `script`, never on `start` or `end`.
- `live_artifacts: [{ name, port_type, instructions }]`, or
  `free_live_artifacts: true`: files published while the node works.
- `skills: [{ id: tdd, name: tdd }]`: skills attached to the node.

**Where a node works** (`isolated_worktree:`). Every `agent` and `script` states
it, even when it equals the default:

- `false`: the Run's shared worktree. The default, and almost always right.
- `true`: a sub-worktree of its own, for parallel work on the same files.

Never write git steps in a node's prompt: the runtime commits what a node left
behind and merges an isolated worktree back before the downstream starts.

**Inputs are emergent** on `agent` and `script` nodes: each incoming edge
creates an input named after the edge's target port. Do not declare `inputs:`
on them; `start` and `end` keep their declared ports.

## Edges

```yaml
edges:
  # One output carried.
  - source: { node: implement, port: out }
    target: { node: review, port: in }
    repeated: true                # optional; the target reads every iteration of the source

  # Several outputs of the same source on ONE edge: it fires once and drops one
  # input per carried output, each named after its output. `port:` or `ports:`,
  # never both; prefer `port:` when one output is carried.
  - source: { node: design, ports: [spec, mockup] }
    target: { node: implement, port: in }
```

### Conditions and `else`

A `when` reads the frontmatter of the source's output. The edge fires only when
the condition holds.

```yaml
  - source: { node: review, port: out }
    target: { node: ship, port: in }
    when:
      Verdict: { eq: Pass }

  # The fallback: fires when no sibling edge of the same source output matched.
  - source: { node: review, port: out }
    target: { node: implement, port: in }
    else: true
```

- **Operators**: `eq`, `neq`, `lt`, `lte`, `gt`, `gte`, `in`, `not_in` (`in`
  takes a list). Several operators on one field must all hold.
- **Special fields**: `iter` (the loop iteration, from 1; `iter: { eq: 1 }` for
  a step only on the first lap) and `$variables` as operands
  (`score: { gte: "$min_score" }`).
- **Multi-output edge**: qualify the field with the output it reads,
  `<port>.<field>` (`spec.has_design_work: { eq: true }`). `iter`, `$variables`
  and `any` are never qualified.
- `any: [ {A}, {B} ]` holds when one of its clauses holds. The grammar accepts
  it, but `SKILL.md` asks for **one field per condition**: prefer two edges.
- `when` and `else` are exclusive on one edge. Give every conditional edge an
  `else` sibling, so the run never ends unrouted.
- `limit: true` is no condition: see « Bounded loops ».

## Bounded loops

```yaml
loops:
  - id: loop-review
    kind: bounded
    members: [implement, review]  # nodes that re-run together
    max_iter: 3                   # always set; a number or "$max_iter"
```

The `else` edge from a member back to the region's first node closes the loop;
`max_iter` bounds it.

The loop leaves through its success edge (`Verdict: { eq: Pass }`), at the last
lap as at any other. What follows a last lap that still fails is up to you:

- **An edge with `limit: true`**, the « limit reached » edge: it is followed when
  the loop asks for one more lap and has none left, and only then.

  ```yaml
    - source: { node: review, port: out }
      target: { node: ask-a-person, port: in }
      limit: true
  ```

  It goes from a member of a bounded loop to a node outside it, or to `end`. It
  takes no `when` and no `else`, and a loop has one at most: anything else is an
  error, shown in the editor, and the launch is refused. Its target reads the
  output of the member that asked for one more lap. It follows the cap in force:
  laps given during the run are played first. It is not followed when
  `max_cost_usd` is reached, nor when the loop is closed by hand
  (`pdo run region <run> <region> --end`).
- **No such edge**: the region stops re-entering and parks the run, awaiting the
  user, with the reason `region_exhausted`: never a silent stall, never an end. A
  human reads why the loop did not converge, then raises the cap
  (`pdo run region <run> <region> --max <n>`, the next lap starts at once) or
  cancels the run (`pdo run cancel <run>`).

Do not write it as a condition on the lap (`iter: { gte: 3 }`): that one also
fires when the last lap passes, and does not follow a cap raised during the run.

One loop per pipeline, never nested: an inner loop goes into its own pipeline,
which the outer one orchestrates.

## Convergence

There is no merge node. Wire several edges into a node: it waits until each
incoming edge has fired or died, and reads only the branches that fired (edges
of the same name group into one input). An isolated branch's code is already on
the Run's branch when the node starts.

## Layout fields

They persist in the file and are **excluded from the semantic diff**: they
change how the canvas draws the pipeline, never how it runs.

```yaml
  - source: { node: review, port: out }
    target: { node: implement, port: in }
    else: true
    source_anchor: { side: left, offset: 32 }   # where the wire leaves the source
    target_side: left                            # the side the arrow lands on
    target_anchor: { side: left, offset: 32 }   # where on that side
    mode: manual                                 # routing pinned to the waypoints
    waypoints: [ { x: 280, y: 205 }, { x: 280, y: 105 } ]
    condition_label_pos: { x: 300, y: 150 }     # where the when / else / limit pill sits
    show_output_labels: true                     # name the carried outputs on the canvas
    output_label_pos: { out: { x: 330, y: 190 } }
```

- **`mode`** is a **routing mode**: absent (or `auto`), the canvas computes a
  right-angle path and recomputes it when a card moves; `manual` pins the path
  to `waypoints`, absolute canvas coordinates. It is layout only and never
  holds the run: the edge fires the same way in both modes.
- **Sides**: `left`, `right`, `top`, `bottom`. `offset` is the distance in px
  along the side, from its start (top for a vertical side, left for a
  horizontal one). Without `source_anchor`, the wire leaves from the middle of
  the right side; without `target_side`, it lands on the left.
- **Card size**: the file stores every card as **208 × 65 px**, top-left corner
  at `view`. The canvas draws a card with several outputs taller and shifts
  what lies below by as much, waypoints included. Compute every position on
  208 × 65 cards.
- **Notes**: `notes: [{ id, content, view: { x, y } }]`, inert text on the
  canvas, for the pipeline's one-sentence description.
