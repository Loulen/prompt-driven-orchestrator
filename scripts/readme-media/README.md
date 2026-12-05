# `make readme-media`

Records the README media: the hero and one GIF (plus a JPG poster) per row of the features table.
Each **scene** is filmed on the real UI of a **demo instance** ([ADR-0074](../../docs/adr/0074-les-medias-du-readme-sont-joues-par-de-vrais-agents-sur-une-instance-de-demo-isolee.md),
CONTEXT.md « Médias du README »). The prerequisites, what a regeneration costs and when to run one
are in [Prerequisites, cost, when to regenerate](#prerequisites-cost-when-to-regenerate).

What the tool films comes from a **media config** ([The config](#the-config)): the core's own,
`readme-media.config.mjs`, unless `CONFIG=` names another repo's
([From another repo](#from-another-repo)).

```bash
make readme-media                 # every scene → .readme-media/ (not versioned)
make readme-media SCENE=stats     # one scene (comma-separated for several)
make readme-media SCENE=stats VARIANT=b   # one variant, while tuning a scene
make readme-media-publish         # selected variants → docs/assets/readme/<scene>.gif + .jpg
make readme-media-export          # the target pipelines → your library, as readme-* (to redraw them)
make readme-media-import          # your readme-* pipelines → fixture/targets/
make readme-media CONFIG=/path/to/media.config.mjs           # another repo's scenes, from this checkout
make readme-media-publish CONFIG=/path/to/media.config.mjs   # … into that repo's destination
```

## Prerequisites, cost, when to regenerate

| Tool | Why |
| --- | --- |
| Node.js 22.13 or newer | the script, and `node:sqlite` for the mocked history |
| `ffmpeg` (with `ffprobe`) | cutting, framing and encoding the GIFs and posters |
| Playwright's Chromium: `cd frontend && pnpm install && pnpm exec playwright install chromium` | filming the UI |
| `tmux`, `git` | the demo daemon, like any PDO |
| An authenticated harness (`claude`) | only for the scenes played live: its auth files are copied into the demo `HOME` for the recording, then wiped |

Cost of a regeneration: the Stats scene uses a mocked history, and the Visual pipelines and Routing
scenes are canvas gestures; each costs nothing but about a minute. Each live scene (hero, diff
review, interactive & orchestrator nodes…) runs real `claude` sessions on `claude-opus-5-5`, stopped as soon as the
scene is recorded. The hero runs the complete demo pipeline twice, one run per variant, each to its end
(a few minutes each, more if the reviewer sends a lap back); a run that does not end on a `pass`
verdict fails the scene. Typed outputs and Diff review each play one run to the end (off camera, a few minutes),
shared by their two variants; Diff review then wakes the run's manager once per variant for its
answer. Interactive & orchestrator nodes plays one run per variant: its `implementer` asks a question,
gets the answer typed in its terminal, then starts two child runs of the whole pipeline (a minute or
two each). The reviewer drives Playwright's Chromium from your cache (`~/.cache/ms-playwright`). Each regeneration also adds its GIFs to
the git history, since they are committed without a weight budget.

When to regenerate: only when a scene visibly changes (the UI it films, the copy of its README row),
and only that scene (`SCENE=…`). Open both variants from `.readme-media/`, pick one in `selection.txt`,
publish, then commit `docs/assets/readme/` and the selection. Switching to the other variant later
is a one-line edit and `make readme-media-publish`; nothing is recorded again.

## The config

A config is an ES module whose default export lists what a consumer owns (`lib/config.mjs`). Every
relative path resolves from **the config file's folder**, never from the caller's cwd.

| Field | Required | What | The core's (`readme-media.config.mjs`) |
| --- | --- | --- | --- |
| `binary` | yes | the PDO binary the demo daemon runs, and the `pdo` first on its sessions' `PATH` | `../../target/debug/pdo` |
| `scenes` | yes | the folder of the scene files (`<name>.mjs`; `_*.mjs` are helpers) | `./scenes` |
| `selection` | yes | the selection file, `<scene> <variant>` per line | `./selection.txt` |
| `review` | yes | the review folder: two variants per scene, `manifest.json`, the raw takes under `.work/` | `../../.readme-media` |
| `destination` | yes | where `publish` copies the selected `<scene>.gif` + `.jpg` | `../../docs/assets/readme` |
| `fixture.repo` | no | a folder copied as a fresh git repo to `~/code/<its name>` of the demo `HOME` (`instance.repo`; null without it) | `./fixture/shop-app` |
| `fixture.pipelines` | no | the demo library: a folder copied as is into `~/.pdo/pipelines` (`<name>.yaml`, `<name>.prompts/`), or a `function(libraryDir)` | the target pipelines, installed as drawn |
| `seed` | no | the **bootstrap**: `async (instance, scene) => {}`, run on each scene's fresh instance, before its `setup` | the mocked history, for the scenes with `needs: ["history"]` |
| `playwright` | no | the folder `@playwright/test` resolves from | `../../frontend` (also the default) |

A config with a missing or misspelt field, a path that does not exist, or (for `record`) a binary
that is absent or not executable fails at once, with the config file, the field and the resolved
path in the message. `record` checks the binary before it starts a browser; `publish` does not need
one.

The bootstrap gets the started instance: `instance.api(method, route, body)` calls the demo daemon's
HTTP API, and `instance.exec(command, args)` runs a command against it (the demo `pdo` first on the
`PATH`, the demo `HOME`, `PDO_PORT` and `PDO_DAEMON_URL` set, every `PDO_*` of the caller dropped,
from the fixture repo, or the demo `HOME` without one) and resolves to its stdout. A scene reaches
the same instance as `ctx.instance`, so `pdo …` can run while the browser films.

## From another repo

A repo of extensions keeps its scenes, selection, fixture and config, and calls the tool from a
checkout of the core at the tag it pins. Nothing of the tool is copied:

```text
my-extensions/
  media/
    media.config.mjs    # binary, scenes, selection, review, destination, seed
    seed.sh             # the bootstrap's data, by `pdo ext …`
    scenes/board.mjs
    selection.txt
  docs/media/           # the published GIFs and posters
```

```js
// media/media.config.mjs
import { fileURLToPath } from "node:url";

export default {
  binary: "../target/release/pdo",       // your build: never the core's
  scenes: "./scenes",
  selection: "./selection.txt",
  review: "../.readme-media",            // add it to your .gitignore
  destination: "../docs/media",
  async seed(instance) {
    // Your data, through the demo instance's CLI or API (no mocked history):
    // here a script of yours that calls `pdo ext <id> …`, aimed at the demo daemon.
    await instance.exec(fileURLToPath(new URL("./seed.sh", import.meta.url)));
  },
};
```

```bash
git clone --branch v<tag> git@github.com:Loulen/prompt-driven-orchestrator.git ../pdo-core
(cd ../pdo-core/frontend && pnpm install && pnpm exec playwright install chromium)
make -C ../pdo-core readme-media CONFIG=$PWD/media/media.config.mjs
make -C ../pdo-core readme-media-publish CONFIG=$PWD/media/media.config.mjs
```

`CONFIG` takes an absolute path, or one relative to the core checkout. With `CONFIG`, `make
readme-media` does not build the core: the binary is yours. Everything else holds as for the core:
one sealed demo instance per scene (its own cwd, `HOME` and port, torn down on any exit), two
variants per scene in **your** review folder, and only the variant your selection names published,
into **your** destination. `make readme-media-export` / `-import` move the core's target pipelines
and refuse another config.

A scene of another repo only talks to `ctx` (the table in [Adding a scene](#adding-a-scene)). To
reuse a helper of the tool, import it from the checkout the tool runs from, given in
`README_MEDIA_TOOL`:

```js
import path from "node:path";
import { pathToFileURL } from "node:url";
const { forbidAgentLaunch, assertNoAgent } = await import(pathToFileURL(path.join(process.env.README_MEDIA_TOOL, "scenes", "_no-agent.mjs")).href);
```

## What a run does

For each scene, in its own throwaway instance:

1. **Demo instance** (`lib/demo-instance.mjs`). It runs the config's binary (the core's: the checkout's `target/debug/pdo`) as `daemon` from a
   throwaway working directory (the event log follows the cwd), with a throwaway `HOME` (pipelines,
   skill bank, profiles, prices, transcripts) and a free port (the tmux socket `pdo-<port>` follows the
   port). The cwd sits where an installed PDO runs (`~/.pdo/app` of the demo `HOME`). Every `PDO_*` variable of the calling shell is dropped. A `pdo` pointing at that
   binary comes first on the node sessions' `PATH`. The library is the config's `fixture.pipelines`;
   the core's gets the **target pipelines** as is
   (see [Target pipelines](#target-pipelines)): `implement-review` complete and `prod-check`, and
   its `fixture.repo`, `fixture/shop-app/`, is copied as a fresh git repo to `~/code/shop-app` of the demo `HOME`: the UI
   reads it `~/code/shop-app`, like on a real machine. The first `GET /settings` (host probes, slow
   on a busy machine) is paid off camera before the scene.
   The demo `HOME` gets a `.tmux.conf` (focus events on, so Claude Code prints no tmux hint on
   camera), and the sessions find Playwright's browsers in your cache (`PLAYWRIGHT_BROWSERS_PATH`).
2. **Auth** (`lib/credentials.mjs`). Only for the harnesses the scene plays live (`live: ["claude"]`):
   the auth files are copied into the demo `HOME`. For claude that is `~/.claude/.credentials.json`,
   plus a `.claude.json` holding only the account block and the fixture repo's trust. Every file is
   recorded in `state.json` **before** it is written. The demo `~/.claude/settings.json` (not a
   secret) also sets Claude Code's status line to the model the session runs, so the filmed terminal
   reads `Opus 5.5 · claude-opus-5-5`.
3. **Bootstrap** (the config's `seed`). The core's is its **mocked history** (`needs: ["history"]`, `lib/history-plan.mjs` + `lib/history-write.mjs`). About
   205 runs of `implement-review` over the last 30 days (their run snapshot is derived from the
   complete target, `lib/demo-pipeline.mjs`), with synthetic claude/copilot/pi transcripts and
   a manual price table. Like a real run, each one leaves its pipeline in the fixture repo
   (`.pdo/runs/<run>/pipeline.yaml` and `pipeline.prompts/`): a mocked run clicked in the rail opens. Apart from them, 100 fires of the (disabled) `prod-health-check` trigger, each
   the start of a `prod-check` run (its own target's snapshot): 10 found a real incident
   (`Incident_found = true`: Orchestrate Fix, then Notify Slack), the others were false alarms
   (`Incident_found = false`: straight to End). Their sessions bill no turn and name no model, so they
   stay out of the Stats by model, which are computed on `implement-review` alone; they draw from
   their own seeded stream, so the `implement-review` history is the same with or without them. The
   plan is pure and deterministic (seeded); its targets are tested (`test/history-plan.test.mjs`) and
   so is the Stats API reading it (`test/demo-instance.test.mjs`).
   It is anchored on the recording time, though: each take shifts the dates, and the 30-day Stats
   window keeps a slightly different share of the runs, so the amounts filmed in `stats` change from
   one take to the next. A `make readme-media-publish` rewrites `stats.*` with the new figures.
4. **Recording** (`lib/recorder.mjs`). Playwright films each variant. The synthetic cursor
   (`lib/cursor.mjs`) is injected before the app on every document. Markers, kept windows and ×8
   stretches build the timeline. The page opens on a dark, ticking page, so the video starts at the
   timeline's 0 even when a scene waits before its first `goto`. The **screen guard**
   (`lib/screen-guard.mjs`) samples the filmed DOM every 250 ms: a `/tmp/pdo-readme-media` path drawn
   inside the crop (a text node, an input's value) during a stretch the GIF keeps fails the variant,
   before its montage. A path outside the crop, hidden, in an attribute or in a cut stretch passes.
   Every scene gets it; there is nothing to declare.
5. **Montage** (`lib/montage.mjs`). It keeps the timeline, cuts the waits, crops, and bakes in the
   window chrome (rounded corners, traffic lights, shadow). Then it encodes the GIF (15 fps, 960 px
   wide by default) and the poster, which is the last frame, i.e. the end state. ffmpeg runs
   asynchronously, so a Ctrl+C mid-encode is handled at once and kills it. Each variant is encoded
   under `.work/` and lands in the review folder together with its manifest entry: an interrupted
   run leaves the previous GIF and its entry, never a new GIF under a stale entry.
6. **Teardown**. The daemon is stopped, the demo tmux server is killed (every agent with it), and
   the script **waits for every process of the demo to really exit** before it goes on: the panes
   and their descendants, plus (Linux) any process whose HOME is the demo HOME or whose cwd is under
   the root. A `claude` that got the hangup takes a few seconds to wind down and writes under its
   HOME on the way out, so removing the root before it exits would let it recreate an orphan
   `/tmp/pdo-readme-media-*`. A process still alive after 10 s is killed. Then the auth files are
   wiped and the root is removed. This happens after each scene, and on any exit:
   failure, uncaught error, Ctrl+C, SIGTERM. A run killed with SIGKILL leaves its `state.json`, and
   the next start finishes the teardown. `KEEP_DEMO=1` keeps the root for inspection (auth still wiped).

Output (in the config's `review` folder; the core's is `.readme-media/`): `.readme-media/<scene>/<variant>.gif|.jpg`, `.readme-media/manifest.json` (per variant:
duration, weight, dimensions, markers, warnings), and the raw takes with their cut plan
(`timeline.json`) under `.readme-media/.work/`.

## Target pipelines

The pipelines the scenes show are **drawn by the maintainer** in the PDO editor, and the tool
installs them **as is** ([ADR-0074 §6](../../docs/adr/0074-les-medias-du-readme-sont-joues-par-de-vrais-agents-sur-une-instance-de-demo-isolee.md),
CONTEXT.md « Pipeline cible »). They live in `fixture/targets/`, with their prompts:

| Target | State | Demo name | Library name | Scenes |
| --- | --- | --- | --- | --- |
| `implement-review.pipelines.yaml` | built: `Start → implementer → End` | `implement-review` | `readme-pipelines` | Visual pipelines |
| `implement-review.yaml` (+ `implement-review.prompts/`) | complete: `implementer → reviewer`, loop ↻ 5 on `review.verdict = fail`, exit on `verdict = pass` | `implement-review` | `readme-implement-review` | Routing & loops, the hero, every live scene |
| `prod-check.yaml` (+ `prod-check.prompts/`) | the pipeline the `prod-health-check` trigger fires | `prod-check` | `prod-check` | Triggers |

The same `implement-review` is built (Visual pipelines), loops (Routing & loops), then runs (the
hero). The built state has no prompts of its own: it takes `implement-review`'s, for its nodes.

**Installed as is.** A fresh demo instance gets `implement-review` (complete) and `prod-check`: each
file byte for byte, only its `name:` line set to the demo name, and its prompts next to it. The tool
never generates or moves a position, an anchor, a route or a label. The built state shares its name
with the complete one, so the scene that films it swaps it in. The mocked history's run snapshot is
**derived** from the complete target (`runSnapshot`): nothing is copied by hand, so a redrawn target
changes the history with it.

**Redrawing a target.** Never edit a target's layout by hand:

1. `make readme-media-export` copies the three targets into your library (`~/.pdo/pipelines`) as
   `readme-pipelines`, `readme-implement-review` and `prod-check`, with their prompts. A pipeline
   already there and identical is left alone. One that differs (you modified it since the last
   export) is **never overwritten**: the export writes nothing and names it. Import it first, or
   delete it from your library.
2. Open them in your PDO editor, move nodes, anchors, routes and labels, edit a prompt, save.
3. `make readme-media-import` copies them back into `fixture/targets/`, `name:` set back to the demo
   name, prompts included (those of `readme-implement-review`: a different prompt in
   `readme-pipelines` is reported, not imported). An export followed by an import without a
   retouch changes no file.
4. Review the diff, record the scenes that show the target, commit.

The targets follow the product's edge model (#840): if that model changes, redraw or migrate them.

**The socle, for a scene** (`lib/targets.mjs`, `scenes/_canvas.mjs`):

| | |
| --- | --- |
| `installTargetPipeline(instance, id, { yaml })` | install a target in the demo library (prompts included) and wait until the daemon serves it; `yaml` overrides its text, e.g. with a node flag on |
| `restoreDemoPipeline(instance)` | put the complete `implement-review` back (a variant that saved the canvas changed it) |
| `withNodeFlags(yaml, node, { orchestrator: true, interactive: true })` | the target with flags (any `key: value` line) on for one node, every other byte kept |
| `targetPipeline(id)`, `readTarget(id)`, `targetYaml(id)` | a target parsed, its YAML and prompts, its YAML under the demo name |
| `runSnapshot(pipeline)` | the run snapshot a daemon freezes at run start (`node_defs`, and the edges as drawn) |
| `startState(target, drawn)`, `gestureDrift(saved, target)`, `drawnRoute`, `cursorPath` (`lib/build-scene.mjs`) | a building scene's start, and what its gestures missed (see [Scenes that build](#scenes-that-build)) |

## Choosing and publishing

`selection.txt` (versioned) holds one line per README scene: `<scene> <variant>`.
`make readme-media-publish` copies **only** those variants from `.readme-media/` into
`docs/assets/readme/<scene>.gif` and `.jpg`, the paths `README.md` and `docs/readme/README.fr.md`
point at. To publish the other variant, edit the line and publish again: nothing is recorded. A
line whose scene has no file yet is skipped. A selected variant that was never recorded is an
error.

## Adding a scene

A scene is **one file**: `scenes/<name>.mjs`. The folder is listed at run time, so there is no
registry to edit, and two scenes written in parallel never touch the same file. `selection.txt`
already has a line for every scene of the README. Files starting with `_` are helpers, not scenes.

```js
// scenes/triggers.mjs
import { sleep } from "../lib/demo-instance.mjs";

export default {
  name: "triggers",            // = the file name, = the README slot docs/assets/readme/triggers.gif
  title: "Triggers",
  needs: ["history"],          // seed the mocked history (runs, Stats, trigger fires)
  live: [],                    // harnesses played live: their auth is staged, e.g. ["claude"]
  async setup(instance) {},    // optional: API calls on the fresh instance (instance.api(...))
  variants: [                  // exactly two
    {
      id: "a",
      label: "Guard dry-run, then fire history",
      viewport: { width: 1200, height: 760 },
      crop: { x: 180, y: 60, width: 1020, height: 640 },   // optional: focused crop (zoom)
      gifWidth: 960,                                         // optional (the hero may be wider)
      localStorage: { "pdo.layout.run": { left: 15, center: 42, right: 43 } }, // optional
      markers: ["guard-tested", "history-shown"],            // the manifest checks they were set
      async play(ctx) {
        await ctx.goto("/");
        await ctx.click(ctx.page.getByText("Triggers"));
        ctx.mark("guard-tested");
        await ctx.hold(1500);                                // end state = poster
      },
    },
    { id: "b", /* … */ },
  ],
};
```

What `play(ctx)` gets:

| | |
| --- | --- |
| `ctx.page`, `ctx.instance` | the Playwright page, and the demo instance (`url`, `repo`, `home`, `api(method, route, body)`, `exec(command, args)`) |
| `ctx.goto(route)` | open a route of the demo UI; the cursor stays where it was |
| `ctx.moveTo(target)`, `ctx.click(target)`, `ctx.hover(target)`, `ctx.drag(from, to)`, `ctx.scroll(dy)` | eased, real mouse gestures. `target` is a locator or `{x, y}`. The cursor shows a green ring on click, is pressed (×0.88) during a drag, and draws a dashed orange line. It follows the real pointer with no transition: a transition retargeted on every move froze it during a canvas connection drag |
| `ctx.mark(name, { before, after })` | a key moment. The GIF keeps `before`/`after` ms around it (default 1.2 s / 1.8 s) |
| `await ctx.keep(fn)` | keep what `fn` films at normal speed (a gesture between markers) |
| `await ctx.fast(fn, { speed: 8 })` | film `fn` fast-forwarded (an agent working) |
| `await ctx.hold(ms)` | stand still and keep it. End every variant on one: the last frame is the poster |
| `ctx.warn(message)` | a warning for the manifest, the take kept (a building scene's drift from its target) |

Whatever is not in a marker window, a `keep`, a `fast` or a `hold` is cut. A gesture made with
`ctx.page` directly (a `locator.click()`, `page.mouse`) is fine off camera, but the cursor overlay
follows it: end it where the next filmed gesture starts. Aim for 8 to 15 s; the
manifest warns outside that range, and a short montage is frozen on its last frame up to 8 s.
Nothing on screen may change after the final `hold`: the video runs a beat past it, and that beat
can become the poster.
A row GIF shows a ~480 px cell: crop on the panel that matters so its text reads at about 1:1
(crop width close to the GIF's content width, ~910 px); a narrower `viewport` lets the page reflow
into that crop.

Pixels and panes. The front draws at its UI scale, 120 % by default (`pdo.ui.scale`, 100 / 110 /
120): a crop measured on screen is in screen px, 1.2 per CSS px. A scene may film at another scale
by setting `pdo.ui.scale` in its `localStorage` (pipelines and review film at 100 %). The
Workbench restores `pdo.layout.run` (the panes in % of the window) only with the CSS width of the
window it was saved in, `pdo.layout.run.width`: the recorder adds it from the viewport and the
scale, so a scene gives the shares alone. The left panel never goes under 200 CSS px, nor the
inspector under 240, whatever the shares say. An empty inspector folds and a selection unfolds
it, resizing the canvas: a scene that films the canvas keeps the inspector open from the start
(Pipeline info, or the selection it films). Record the scene, open both GIFs from `.readme-media/`, pick one in `selection.txt`, then
`make readme-media-publish`.

## The scenes so far

| Scene | Live | What it films | Helpers |
| --- | --- | --- | --- |
| `hero` | `claude` | a real run of the complete `implement-review`, loop included, to a final `pass`: a → zoom on `implementer` and its live terminal ×8, cut, the reviewer's verdict; b (published, design « Variant B ») → live terminal ×8, cut, the `reviewer`'s outputs (verdict + `image_list`) at 1280×760. A lap the reviewer sends back is in the cut; a final verdict other than `pass` fails the variant | `scenes/_live.mjs` |
| `pipelines` | — | builds the target `implement-review.pipelines`: from Start and End, + → Node, `implementer` dragged to its place, then `Start → implementer` and `implementer → End` from the rims (see [Scenes that build](#scenes-that-build)) | `scenes/_canvas.mjs`, `lib/build-scene.mjs` |
| `routing` | — | builds the complete target: the loop edge `reviewer → implementer` and its region ↻ 5, `review.verdict = fail` then `verdict = pass` on the exit, each pill dragged to its place | `scenes/_canvas.mjs`, `lib/build-scene.mjs` |
| `stats` | — | the Stats page over the mocked history | |
| `outputs` | `claude` | a finished run's `reviewer`: its two ports in the pipeline's editor, then on the run an annotated screenshot (lightbox) and the `review` markdown with its Mermaid diagram rendered | `scenes/_live.mjs` |
| `review` | `claude` | a finished run's Review page, zoomed on the commented hunk: a comment on a line, sent to the manager, cut ×8, the manager's own answer in the thread, on one line (the demo HOME's `~/.claude/CLAUDE.md` asks for it; a wrapped answer fails the variant) | `scenes/_live.mjs` |
| `interactive-orchestrator` | `claude` | `implementer`, interactive and orchestrator, asks a question (the « awaiting you » banner), the cursor types the answer in its terminal, then it starts two child runs of `implement-review`, nested under it in the run tree, and waits for them with one bare `pdo run wait --all` | `scenes/_live.mjs`, `scenes/_canvas.mjs` |
| `triggers`, `profiles`, `skills` | — | settings, no agent (see below): the trigger on `prod-check`, profiles and skills on `implement-review` | `scenes/_no-agent.mjs` |

`scenes/_live.mjs` is for the scenes that need real agents: `startDemoRun`
starts a run of the demo pipeline on the fixture repo (`DEMO_TASK`: add a product search),
`completeDemoRun` plays one to the end off camera, through as many loop laps as the reviewer asks
for, and throws unless it completes on a `pass` (`waitRunPassed`, `finalVerdict`: the verdict of the
reviewer's last lap) (a scene's `setup`: `outputs` films one finished run
for both variants, `review` plays one per variant, side by side), `waitNode` / `waitRun` / `waitPane` wait for a node's or a
run's status or for text in its tmux pane, and `stopDemoRun` stops every agent of the run, in a
`finally`, as soon as the variant is filmed: its nodes, its manager (`pdo-mgr-<run>`, started on
demand by a send to the manager), and with `children: true` every child run first (`archive: true`
also takes them off the runs rail). `scrollUntil` wheel-scrolls a panel until an element sits at a
given height: point it `over` a visible element of the panel, never the (off-screen) target. `openRun` selects a run on the rail off camera. Opening a run selects
its live node by itself, so select `Start` first if the filmed click must open the node.
`scenes/_canvas.mjs` is for the edit canvas: `installTargetPipeline` / `installPipeline` /
`restoreDemoPipeline` / `installStartState` put a variant's starting pipeline in place (a variant
that saves changes the library for the next one), `pointOnEdge` (a point on an edge's drawn route:
its hit box's centre is not on it), `zoomCanvas`, `clearToolbar`, `clearSides`, and the gestures of the scenes
that build (below).

## Scenes that build

`pipelines` and `routing` (#882) build on the canvas, and they build **toward their target**: the
last frame, the poster, is the maintainer's drawing (ADR-0074 §6, 2nd grilling Q30 and Q41). The
contract, `lib/build-scene.mjs`, is two pure functions any new building scene reuses:

1. **The scene declares what its gestures draw**, as `drawn` on the scene object:

   ```js
   export default {
     name: "routing",
     drawn: { edges: ["reviewer→implementer"], conditions: ["reviewer→end"] },
     // …
   };
   ```

   `nodes` are node ids (every edge touching them goes too), `edges` are
   `"<source node>→<target node>"` (a loop region whose cycle they close goes too: the editor
   creates it again when the gesture closes the cycle), `conditions` are edges whose `when` and
   pill the gesture sets (the edge itself stays, route and output labels included).
2. **`startState(target, drawn)`** is the target without those elements. It throws when `drawn`
   names something the target does not have. `installStartState(instance, id, drawn)` installs it
   under the demo name before the take (`pipelines`: Start and End where they are drawn; `routing`:
   the complete target without its loop edge, its region and the exit's condition).
3. **The gestures aim at the target's own coordinates**, in flow px, whatever the zoom:
   `dragNodeTo` moves a card to its `view` (`nudgeNodeTo` then corrects, off camera, the few px
   xyflow's drag threshold eats: it presses, jumps past the threshold in one move, the baseline
   xyflow measures from, then goes the missing px exactly, so the card lands on `view` to the px and
   the cut to the final shot shows no shift), `drawEdge` presses the source card's rim at its `source_anchor`,
   drags along the wire the canvas draws for the edge and drops on the target card at its
   `target_anchor` (#840: no port dot, the drop point anchors the arrow). The wire is
   `drawnRoute` (the editor's rule: a 40 px leg straight out of the source side, the waypoints
   squared up, a leg straight into the target side), and `cursorPath` turns it into moves on one
   axis each, without the reversals the canvas merges away. A diagonal move would let the editor's
   grid trace pick its bends by pointer sampling, so the saved route would change from take to take. `dragLabelTo` drags a condition pill or an output tag
   so its centre lands on its `condition_label_pos` / `output_label_pos`. Each measures first,
   then keeps only the gesture on camera (`film: false`: off camera). A stored ordinate is not
   always where the canvas draws it: a card with several outputs is drawn taller than the 65 px
   it was placed for and pushes everything below it down (the front's `lib/growLayout.ts`), so
   the gestures aim through `drawnY(target)`, its copy in `lib/build-scene.mjs`. The press lands
   on the source card's border itself: its rim strip runs from 3 screen px inside to 5 outside,
   and a press deeper inside drags the card.
4. **`saveCanvas`, then `landOnTarget(ctx, id)`**, off camera, after the last gesture (Ctrl+S
   opens the Save dialog, Ctrl+Enter saves a new version, the « Saved » toast is dismissed):
   `gestureDrift(saved, target)` lists where the saved file differs *visibly* from the target
   (node set, positions and isolation marker, edges and the ports their tags name, conditions,
   anchor sides, routes end to end, label positions, loop regions; `DRIFT_TOLERANCE` = 6 flow px).
   A route is compared as `drawnRoute` draws it, not as its waypoints: one bend saved where the
   target has two draws the same wire, and that is no drift.
   Each line lands in the variant's manifest `warnings` as `drift from the target: …`, through
   `ctx.warn`: the take is kept, the maintainer knows the scene needs a retouch. Then the target
   is reinstalled; the helper waits out the daemon's 2 s self-write window (its own save would
   swallow the change), until the tab has reloaded every node at its `view`, and until the tab's
   « changed » dot has faded; the « changed outside » notice the reinstall raises is dismissed.
   The final `hold` films the target: no jump, no « changed on disk ».
   The one trace of the reinstall is the toolbar's Undo/Redo turning grey at the cut: the reload
   resets the editor's history.

What the canvas does not draw is not a drift: prompts, harnesses, a port name without a tag, the
id the editor gives a new node (nodes match by name) or a loop region. A new agent node is
isolated, the target's `implementer` is not: `pipelines` sets « Run worktree » off camera before
the drag, so the marker never shows. Keep every node clear of the toolbar with `clearToolbar`
(24 px under it) and what the take will draw clear of the canvas' sides with `clearSides` (24 px:
the canvas meets the inspector on its right, where a pill came out clipped), once the viewport is
set; crop below the tab bar when the frame has no other use for it, so its « unsaved » dot never
shows.

## Artifact scenes (#859)

- **outputs**: `setup` plays a whole run (`completeDemoRun`); both variants open its `reviewer`.
  The reviewer's prompt (`fixture/targets/implement-review.prompts/reviewer.md`) keeps the review
  short, with a small left-to-right Mermaid diagram (three or four boxes) right after the verdict:
  it reads in the modal without a scroll (a top-down one scales to the modal's width and overflows). The wait for the Mermaid render is cut; the thumbnails and the lightbox image are loaded
  before they are filmed. A run is read-only and its Config tab lists no ports: the declared ports
  are filmed in the pipeline's editor (opened off camera, `reviewer` selected), checked unsaved
  before the take goes back to the run from the rail. On the Run tab the
  finished node's terminal is folded to a bar (#346) and the panel lists its I/O: the one input
  (`code`) above the two outputs. That is how the app shows a finished node, and the scene films it
  as is.
- **review**: `setup` plays **one whole run per variant**, both at once: a variant never films the
  other's comment or reply ("1 sent", a thread already answered). Each variant comments a line the
  demo task always adds (`app.js`'s input listener, `index.html`'s search input; the file's first
  added line otherwise), sends it, and waits for the reply the manager posts with
  `pdo review reply` **in that comment's thread**: nothing is injected. The wait is a short ×8
  stretch, then a cut. The manager is stopped after each variant. Both variants are **zoomed on
  the commented hunk and its thread**: the unified view with the file list closed, in a 760 px
  window cropped under the Review toolbar to 720 px (the file card's left edge to the send bar's
  right end), scaled up to the GIF's 960. The toolbar and the file list are out of frame; the
  comment and the manager's answer fill it. The comments fit on one line of the thread.
- **interactive-orchestrator** (row « Interactive & orchestrator nodes »): each variant installs the
  target `implement-review` with `implementer` interactive and orchestrator (`withNodeFlags`: both
  flags and the two skills the editor's toggles add, every other byte as drawn), starts its run, and
  puts the plain target back in the library as soon as Claude Code is up in `implementer` (the run
  froze its own snapshot at start). So the children are plain runs of the hero's pipeline: they
  neither ask nor orchestrate. The run's task spells out the question (`pdo wait-user --message`)
  and the two `pdo run create implement-review …` commands. The agent's reading is ×8 then cut until
  the node is awaiting and its turn has ended; the answer is typed in the terminal, and its Enter
  lifts the wait (the banner goes); the children's creation is ×8. Variant a ends on the two
  children running, variant b cuts until the first one is done. Both stop and archive the parent and
  its children (and any manager) once filmed.

## Settings scenes (no live agent)

`triggers`, `profiles` and `skills` (#857) film settings, not agents: `live: []`, so no auth is
staged. `scenes/_no-agent.mjs` makes that hold. In the page, every request that could start an agent
session (a new run, a trigger's Run now, a retry) is aborted, and after each variant the demo tmux
socket must hold no session.

- **triggers**: the demo trigger (`* * * * *`, guard `./prod-health-check.sh`) fires `prod-check`,
  shown on the canvas as drawn (panned off camera so the `Incident_found = false` label is not cut),
  and is shown **armed**. The global Trigger pause goes on first, then the trigger is enabled, so the
  scheduler never fires it: `prod-check` never runs live. The pause banner lives in the Triggers tab
  of the left panel: a crops the left panel out, b films the Runs tab. a: Test guard, then the fire
  history. b: the runs rail filtered on the trigger, false alarms (« Alert: checkout p95 spike ») and
  a real incident among them. The guard is a script of the fixture repo
  (`fixture/shop-app/prod-health-check.sh`, probe in `ops/prod-probe.env`): it exits 0 and prints the
  incident report; every mocked fire carries a report of the same shape (its own probe).
- **profiles**: the scene rewrites the demo HOME's copy of the target `implement-review` so both nodes follow
  one profile, « daily driver » (claude · opus · medium). Each variant resets that profile before it
  plays.
- **skills**: the source is a local git repo, `fixture/qa-skills/` copied to `~/code/qa-skills` in
  the demo HOME, so nothing goes over the network; the bank reads it `~/code/qa-skills`. Each variant
  resets the bank to what the fresh instance seeded and puts the target `implement-review` back. The
  pick on `reviewer` is saved: the poster never shows an unsaved pipeline.

## Tests

`make test` runs `node --test scripts/readme-media/test/*.test.mjs`. That covers the config
(`test/config.test.mjs`: the core's resolves to today's paths; another repo's resolves from its own
folder; each missing or wrong field and each absent path is named; `publish` with another config
lands in its destination and leaves the core's assets alone), the targets
(installed byte for byte but `name:`, the run snapshot derived from them, the export / import round
trip and the refused overwrite, on a throwaway `HOME`), the history plan,
the prod-check fires (about 10 % real incidents, each run on the branch of its `Incident_found`, the
Stats unchanged), the screen guard (filmed for real: a demo path on screen fails the variant), the
cut plan, selection and publication, scene discovery (and the markers of each scene), the
building scenes (the start state is the target minus what `pipelines` and `routing` draw, and a
simulated drift lands in the manifest), the manifest (and a variant's atomic landing), a SIGINT mid-encode, the video/timeline alignment, and a
real demo instance
(its library is the targets as is; another repo's instance with no fixture repo, its own library folder, and `exec` aimed at the demo daemon; Stats API ratios, teardown after success / Ctrl+C / crash / hard kill, and an agent that outlives
the hangup; needs `cargo build`), plus
the settings scenes' declarations and fixtures (the guard's exit codes and report, the skills repo).
The full recordings (Stats, triggers + profiles + skills, and a minimal scene recorded and published
from another repo's config) are opt-in: `READMEMEDIA_E2E=1`.
The targets are parsed with `js-yaml`, resolved from `frontend/` like Playwright: run
`cd frontend && pnpm install` once.
