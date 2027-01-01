# PDO features

What each feature of PDO does, in more depth than the [README](../README.md) table. Commands,
settings and the harness support matrix live in [docs/reference/](reference/). The domain
vocabulary lives in [CONTEXT.md](../CONTEXT.md).

## Contents

- [Visual pipelines](#visual-pipelines)
- [Conditional routing & loops](#conditional-routing--loops)
- [Typed outputs](#typed-outputs)
- [Diff review](#diff-review)
- [Triggers](#triggers)
- [Run stats by model](#run-stats-by-model)
- [Interactive and orchestrator nodes](#interactive-and-orchestrator-nodes)
- [Agent profiles](#agent-profiles)
- [Skill bank](#skill-bank)
- [Also in the box](#also-in-the-box)
  - [Isolated worktrees](#isolated-worktrees)
  - [Live sessions](#live-sessions)
  - [Sandbox](#sandbox)
  - [Multi-repo runs](#multi-repo-runs)
  - [Guided tours](#guided-tours)
  - [Page mounts](#page-mounts)
  - [Service & in-app update](#service--in-app-update)
- [How PDO works](#how-pdo-works)

## Visual pipelines

A **pipeline** is a named graph of roles. You build it on a canvas: drop a node (`implementer`,
`reviewer`, a `script`), drag an edge from one of its output ports to the next node, and save. An
`agent` node runs a harness with the role's system prompt; a `script` node runs your bash, with no
LLM involved.

Underneath, a pipeline is plain YAML plus one prompt file per node, so it diffs, reviews and
travels like code (export and import carry its skills along). A run opens read-only: you follow it,
and a node's Config shows its prompt and skills without letting you change them. The Edit pencil ›
**Edit for this run** unlocks the graph while the run is going: nodes that already run stay as they
are, the scheduler picks up the new graph on its next tick, and **Save for this run** changes that run
only. Making the change the default for everyone is a separate, warned gesture (**Overwrite default
pipeline…**, which names the triggers it affects); **Edit source pipeline** opens the shared pipeline
in its own tab.

Decisions: [ADR-0003](adr/0003-stack-rust-react-xyflow.md),
[ADR-0007](adr/0007-edit-during-run.md),
[ADR-0085](adr/0085-le-pilotage-d-un-run-est-en-lecture-seule-l-edition-est-un-geste-explicite-limite-au-run.md),
[ADR-0017](adr/0017-script-node.md),
[ADR-0059](adr/0059-les-pipelines-appartiennent-a-l-instance-et-voyagent-par-document.md).

## Conditional routing & loops

Routing lives on the edge. An edge can carry a `when:` clause that reads the frontmatter of the
artifact leaving its source port, a pipeline variable, or the loop counter `iter`. Predicates are
mechanical: `eq`, `neq`, `lt`, `lte`, `gt`, `gte`, `in`, `not_in`. An `else` edge fires only when no
sibling edge matched. There is no LLM router: an LLM never decides which node runs next.

Drag an edge back from `reviewer` to `implementer`, set `verdict = fail`, and PDO turns the cycle
into a named, **bounded loop** (`↻ 1/8` on the canvas) with a `max_iter`, so a cycle can never run
forever. A **collection loop** fans a node out over a list field of its input, with laps running in
parallel. Each lap gets its own item: an agent reads it in its preamble, a `script` in `$PDO_ITEM`
(and the number of laps in `$PDO_ITEM_TOTAL`). A collection holds one node: a pipeline with a larger
one is refused at launch.

A bounded loop may have one **« limit reached » edge**, written `limit: true` on an edge from a
node of the loop to a node outside it, or to `End`:

```yaml
  - source: { node: tester, port: review }
    target: { node: ask-a-person, port: review }
    limit: true
```

It is followed when the loop asks for one more lap and has none left, and its target reads the
output of the node that asked. A verdict that leaves the loop follows its own edge alone, at the
last lap too. The edge follows the cap in force: laps given during the Run are played first. It
takes no condition, and it is not followed when the loop reaches its cost cap or is closed by hand.
A second one in the same loop, one that leaves no bounded loop, or one with a `when:` or an `else:`
is an error in the editor, and the launch is refused with the same words. Without this edge, a loop
out of laps waits for you. The canvas draws it in amber, from the frame of the loop.

The editor writes it for you, in two ways that change the same edge. In the panel of the loop, the
menu **« Out of laps »** says « Wait for me » (no edge) or « Go to » a node outside the loop, or End.
On the canvas, the round handle on the right side of the loop's frame is pulled to that node; it is
full when the edge exists. A new target replaces the former one, and one Undo takes each change back.
A loop of one node has no frame, so the menu alone.
A node that leads back to the loop is refused, with the reason, when it runs before the loop or always
goes back to it: the loop has no lap left, so nothing would follow. One that may also leave is accepted.

A loop that used all its laps on a verdict that leads nowhere makes the run wait for you: its Info tab
and the loop on the canvas say so, and offer « Add laps… », « Continue to <exit> » and « Cancel run ».
Laps can be given earlier too, from the loop's panel (its `↻` counter), or by raising `max_iter` in
« Edit for this run ». « Continue to » is refused when a node after the exit has already run without
it: the notification names that node, and the ▶ of the exit still runs it.

On a Run, select an edge: its panel opens on **In this run**, one line per lap, the latest first,
« taken » or « not taken » with the value its condition read (`verdict = FAIL`), or a single line
out of a loop. It names the nodes the target of a taken edge still waits for, and says when a route
was forced. On the canvas the latest lap shows: the edges taken in green, the others faded. The
answer is worked out when you read it, from the Run's log and its artifacts, with the scheduler's
own routing: a Run archived long ago has it too. An edge whose output is gone says that it cannot be
judged. So does one you drew or rewrote during the Run, for the laps played before your last save,
and the end of a loop whose number of laps you changed. Edges between the same two nodes run side by
side, each with its own condition.

Each loop shows what it spent since it was entered, after its counter (`↻ 3/5 · ~$1.20`), with each
member's share in the tooltip. A bounded loop also takes a cost cap, `max_cost_usd` (a dollar amount
or a `$variable`): once the loop's cost reaches it, the lap in progress finishes, the next one does
not start, and the run waits « budget reached » for you to raise the cap or end the region. It never
follows the loop's « limit reached » edge and never fails the run. The cap changes live: « raise cap »
opens « Edit for this run » on it, and saving a higher cap starts the next lap at once; a cap
lowered under what the loop already spent stops it at its next re-entry, never mid-lap. The same
lever is `pdo run region <run> <region> --max-cost <usd|none>` and the `set_region_max_cost` run
command.

Branches converge on any node: wire several edges into an `agent` and it waits until each incoming
edge has fired or died, receives only the outputs of the branches that fired (same-named edges group
into one input), and finds each isolated branch's code already merged back on the run's branch. A
guarded edge out of a bounded loop has not died while the loop still turns: the node waits for the
loop to exit (on its guard, or exhausted), never starts on the FAIL of a lap in between. An edge out
of a collection hands over the output of every lap, in the order of the items. A
node whose every branch died is skipped; if that makes `End` unreachable, the run halts explicitly
(« unrouted ») instead of stalling. There is no dedicated Merge node: the converging node carries its
own prompt, so it can do real synthesis work.

A node skipped because its branch was not taken fires nothing: what it fed does not receive it (its
preamble says « not taken », a `script` gets an empty `PDO_INPUT_<PORT>`), and an `End` reachable only
through it stays unreached, so the run waits « unrouted » for you to force a route. A node you skip
yourself (`pdo node skip`, with or without `--output`) feeds what comes after it as if it had run.

A skipped node keeps a ▶: it runs the branch as if it had been taken (a Retry: next iteration, the
skipped nodes downstream evaluated again, a finished run re-opened).

Some nodes you only want when you ask for them: a review, a diagnosis, a report. Turn **On demand**
on (an `agent` or a `script`) and the runtime never launches the node nor skips it. In the run its
card stays greyed with a ▶; you launch it while the run goes or after it ended (the ▶ re-opens a
finished run, which ends again once the node is done). It reads the last completed output of each
upstream node; an input whose upstream produced nothing yet is named absent in its preamble, and a
script gets an empty `PDO_INPUT_<PORT>`. It holds no downstream node until you launch it; once it
completes, a downstream node not launched yet runs, one already done is not run again.

By default a run ends at `End`, even if a node it launched still works. In Pipeline info, **Wait for
started nodes** makes it wait: the run stays running, says « waiting for N started nodes » (its End
card already reached), and ends when the last of them completes.

Decisions: [ADR-0002](adr/0002-mechanical-conditionals-only.md),
[ADR-0011](adr/0011-conditional-edges-and-loop-regions.md),
[ADR-0026](adr/0026-collection-region-live-wiring.md),
[ADR-0082](adr/0082-la-convergence-est-portee-par-tout-noeud-le-merge-est-retire.md),
[ADR-0086](adr/0086-un-noeud-a-la-demande-n-est-ni-attendu-ni-skippe-par-le-graphe.md).

## Typed outputs

Each node declares its output ports: what it hands over. A port can be markdown with a frontmatter
schema (the `verdict` a routing edge reads), an `image_list` (annotated screenshots, shown as
thumbnails and opened in a zoomable viewer), `html` (rendered in a sandboxed frame), or `files` (one file or more, of any format; the
node downstream reads the whole folder). Markdown renders with its Mermaid diagrams, zoomable in place and opened large in the same viewer as its images, which pages through all of them. Every artifact
of the run view downloads, and a `files` port downloads as one zip.

PDO validates each output when the node completes. A missing file or a frontmatter field that breaks
the schema refuses the completion, and the agent is told why in its own session, before the next node
starts. Artifacts live in the run's blackboard and survive archiving.

**Live artifacts** let you follow the work while it happens, apart from the outputs. A node can
declare some in the inspector's *Live artifacts* section (name, type, expected content, frontmatter
schema), and « Free live artifacts » lets it publish others of its own. The preamble tells the agent
to publish them in the `live/` folder of its iteration, early, then as it goes. The node panel lists
them while the Run goes, the frontmatter as tags, an amber tag where it misses the declared schema,
« not produced » for a declared one not written yet, « free » for one nobody declared. Nothing checks
them at completion and no edge carries them: anything the next node needs goes through an output.
An output a pipeline still marks `intermediate` reads as a declared live artifact.

Decisions: [ADR-0010](adr/0010-port-output-as-directory.md),
[ADR-0013](adr/0013-client-side-mermaid-rendering.md),
[ADR-0020](adr/0020-archive-preserves-outputs.md),
[ADR-0028](adr/0028-html-output-port.md),
[ADR-0035](adr/0035-completion-refusal-is-never-2xx.md),
[ADR-0089](adr/0089-l-artefact-live-vit-hors-des-outputs-et-n-est-jamais-exige.md).

## Diff review

The run's **Diff** tab shows everything the run changed since it forked. Its **Review page** button
(the arrow icon at the top right) opens the review page: a diff between any two refs of the run (fork point, run tip, each node's
before/after, the live working tree), side by side, with inline comments on any line. Tick
**Viewed** on a file (or press `v`) to fold it once read: the mark stays in your browser, for that
pair of refs.

**Send to manager** hands your comments to the run's manager agent in one message. It answers each
one with `pdo review reply`, the answer lands in the thread in real time, and the manager can route
the fix back into the pipeline (restart a node, inject an artifact). By default you resolve a
comment; the agent only proposes the resolution. A manager the send starts reads your comments in its
launch prompt. If its agent first asks whether to trust the folder, the thread says the comments
are held and how to go on (answer it in the run's Manager tab); if the manager exits before
answering, the thread says so and **Send again** hands the unanswered comments to a new manager,
as written.

Each comment, reply, resolution and reopening keeps who made it: with an extension that names
people, the thread shows their names, and an extension can complete what you type in the comment
editor (a character opens its suggestions, see [extension-ui.md](reference/extension-ui.md#sources-of-completion)).

Decisions: [ADR-0067](adr/0067-la-relecture-de-diff-est-une-conversation-dans-l-event-log-entre-deux-refs-du-run.md).
Commands: [`pdo review`](reference/cli.md#cli-commands).

## Triggers

A **trigger** starts a run of a pipeline on a cron (five fields, UTC), optionally behind a **guard
script**. The guard runs first, before anything is spawned: exit 0 fires, any other exit skips the
tick, and **the guard's stdout becomes the run's input**. With `* * * * *` and
`./prod-health-check.sh`, a guard that exits 0 only when production is failing turns an outage into
an incident run, with the incident report as input. **Test guard** dry-runs it from the trigger
panel, and the fire history lists every fired and skipped tick.

Other guards follow the same shape: "main broke last night" (the nightly CI run is red) or "red
Dependabot PRs" (the list of failing dependency PRs becomes the input).

One firing is one run, and a trigger skips its tick while its previous run is still alive. PDO keeps
no dedup state: the pipeline mutates what the guard polls (a label, an issue), and that is the dedup
register. A trigger only starts runs; whether the pipeline can push or merge is the pipeline's own
business.

Decisions: [ADR-0012](adr/0012-triggers-and-trust-earned-autonomy.md),
[ADR-0027](adr/0027-manual-trigger-fire-first-class.md).

## Run stats by model

The **Stats** page aggregates your own runs over a period (30 days when it opens): **Runs** (runs,
failures, failure rate), **Sessions**, **Triggers** (fires per pipeline), **Cost** and **Performance**. Cost breaks down by harness, by node, and **by
model then effort**, with the model the execution actually ran on, read from the harness's own
transcript. Performance shows peak context, duration (total, active or waiting on you) and steering
messages per node or per model as box plots. Every summary is a median, never a mean.

Cost is an estimate read from local transcripts: derived for `claude` (tokens × a price table fed
from models.dev, overridable by hand), reported for harnesses that count it themselves. A harness
that cannot tell says "—", never `$0`.

Decisions: [ADR-0022](adr/0022-estimated-cost-from-local-transcripts.md),
[ADR-0029](adr/0029-aggregated-stats-derive-and-index.md),
[ADR-0034](adr/0034-out-of-band-price-fetch.md),
[ADR-0052](adr/0052-un-cout-rapporte-se-convertit-par-une-constante-et-ne-passe-pas-par-la-table-de-prix.md),
[ADR-0065](adr/0065-modele-et-effort-observes-source-d-abord-intention-en-repli.md).
Which harness reports what: [harnesses.md](reference/harnesses.md).

## Interactive and orchestrator nodes

Two flags of a node, apart from its type (`agent`, `script`): **Interactive** (any node) and
**Orchestrator** (an `agent` node). Together they make its **node kind**, and a node can be both.

Turn **Interactive** on and a human talks to the node. When its agent needs you (a question, a
choice, a review), it declares the wait with `pdo wait-user --message "<question>"`: the node and its
run turn **awaiting you**, with the question on the banner. You reply in the node's terminal, and
your Enter lifts the wait. With `--option "<choice>"` (repeatable, `--multi` for several), the agent
proposes its answers: they show as buttons above the node panel's reply box, and a click sends the
choice as your reply. PDO never infers a wait from a silence. Under a harness with a native
question tool (Claude Code's pick-list dialog), the dialog itself declares the wait, its first
question on the banner, and your choice with the arrows and Enter lifts it; Esc keeps the wait.
Under a harness that signals its turn end (Claude Code, pi, GitHub Copilot), an agent that ends its
turn hands the node back to you as well: the node turns awaiting you with « The agent finished its
turn and waits for you » on the banner, even when it asked in prose and forgot `pdo wait-user`.
Under GitHub Copilot, which reports its turn end to no hook, the wait comes from the liveness sweep,
about a minute after the turn ended. That turn end never replaces a wait already declared, and a
node that is not interactive never waits on it. Under Claude Code and GitHub Copilot, a turn the
agent ends while **background work** it launched still runs (a command, a monitor, a subagent, a
detached shell) hands nothing back: the node stays running, since the end of that work wakes the agent.
The same holds for the turn-end auto-completion of any node, which would kill that work. Work with
no end, such as a dev server, keeps the node running: the agent declares the wait with
`pdo wait-user`. Work launched before a stopped session was resumed no longer counts: it died with
that session. When the
agent takes up a turn again on its own, woken by the end of a job it ran in the background, that
wait lifts by itself: within 30 s the node and its run are running again, and the event log says
`agent_resumed`. A wait the agent declared keeps its question until you answer. The node's
completion is guarded until you release it (« Auto-approve when ready », in the menu of
**Approve ▾**) or approve it (**Approve**, greyed while a declared output is missing).

Any node can launch runs itself: `pdo run create` starts a child pipeline (the same one, or
another), so pipelines run pipelines, and `pdo run wait` blocks until a child is done. The daemon
records who launched what, so the run list becomes a **run tree**: children fold under their
parent, with counters for finished, failed, stale and running descendants. A node that launched a
child is a **parent node**: its card shows the counters, its **Orchestration** tab follows its
children to the end, a child that waits for you shows on its parent too, and the node completes
only once every child has ended (a failed child parks it awaiting you). Turn **Orchestrator** on
and the node's agent gets the `pdo-orchestrate` skill, and its Orchestration tab shows from the
start.

Decisions: [ADR-0064](adr/0064-la-provenance-parent-enfant-est-mecanique-et-la-liaison-orchestrateur-est-forte.md),
[ADR-0068](adr/0068-la-liberation-de-la-completion-est-une-garde-du-daemon-pas-un-message-dans-le-pane.md),
[ADR-0069](adr/0069-l-attente-utilisateur-est-declaree-par-l-agent-et-le-suivi-des-enfants-est-un-pull-bloquant.md),
[the native question tool](adr/0110-l-outil-de-question-natif-declare-et-leve-l-attente-par-les-hooks-du-harnais.md),
[the turn end](adr/0113-la-fin-de-tour-d-un-noeud-interactif-declare-l-attente.md).
Commands: [`pdo wait-user`, `pdo run create`, `pdo run wait`](reference/cli.md#cli-commands).

## Agent profiles

An **agent profile** names a harness · model · effort combination once, in Settings. Wherever PDO
picks a harness (node, run, project, instance), you choose **Inherit**, a named profile, or
**Custom**. Change a profile and every node that follows it switches, with no pipeline to edit. The
reference stays live until the node starts, which then freezes its values for that execution.

The **Default** profile is the instance floor (initially `claude`). Before a profile is deleted, PDO
lists everything that still references it.

Each person also picks **their default** (Settings › Agents › My default): one of the named
profiles, kept for them by the daemon. The chain is Instance < You < Project < Run < Node, and the
first tier that names a profile supplies harness, model and effort: your default applies to your
Runs when neither the Run nor its Project names a profile, to the Runs of the Triggers you edited
last, and to the hosted sessions you open. New Run stays on **Inherit** and says what it inherits
("cheap (your default)"); the inspector's Config tab names the tier a node was launched from
(`Actor` for your default). A deleted profile reads `deleted` and the next tier applies. The API:
`GET` and `PUT /actors/me/agent-default` (`{ "profile_id": "…" | null }`).

Decisions: [ADR-0046](adr/0046-le-harnais-est-un-axe-a-quatre-tiers-modele-et-effort-sont-conditionnes-par-lui.md),
[ADR-0057](adr/0057-les-profils-agentiques-restent-des-references-vivantes-jusqu-au-spawn.md),
[the default of an Actor](adr/0118-le-defaut-d-un-acteur.md).

## Skill bank

The **skill bank** holds the skills PDO gives to nodes. Import them from a repository, a subfolder
or a local folder (every folder with a `SKILL.md` is listed, and the ones you tick are filed under a
folder named after the source), or write one by hand with its reference files. Then pick skills for a
node, a run, a project or the whole instance: the effective set is the union of the four.

PDO copies the effective skills into every worktree it creates, where `claude`, `copilot` and
`opencode` read them natively, and keeps them out of version control.

Decisions: [ADR-0062](adr/0062-les-skills-sont-livres-dans-le-worktree-jamais-commites.md).

## Also in the box

### Isolated worktrees

Every run gets its own git worktree and branch, and two runs never share one. Each node picks where
it works: a node works in the run's shared worktree by default, or it opts into a sub-worktree of
its own, merged back into the run's branch when it completes (Workspace: shared / isolated).
Provisioning (files to copy, commands to run) is declared once and frozen per run.

A run's folders (worktree, sub-worktrees, snapshots) live in its repository, under
`.pdo/runs/<id>/`, or under the **Runs root** (Settings › Sandbox & worktrees, `pdo settings set
runs_root=<path>`): `<root>/<repository>/<id>/`. The root is read when a run is created and the run
keeps its folder; `.pdo/pipelines/` stays in the repository.

A run can also start **without repository** (New Run › Repo › No repository, `pdo run create
--no-repo --project <id>`): its nodes work in a `work/` folder of the run, under the Runs root,
else `~/.pdo/runs/<id>/`, with no git. No branch, commit, merge-back, Diff nor Review: only its
artifacts remain. It is launched in a Project, which carries its rights.

Decisions: [ADR-0036](adr/0036-merge-back-resolved-in-the-node-favour.md),
[ADR-0060](adr/0060-l-isolation-est-un-choix-du-node.md),
[ADR-0108](adr/0108-l-isolation-est-un-opt-in.md),
[ADR-0061](adr/0061-le-provisionnement-de-worktree-est-declaratif-additif-et-gele-par-run.md),
[draft: the run without repository](adr/0119-le-run-sans-depot.md).

### Live sessions

Every node runs in a tmux session you can watch from the web terminal, type into, or take over. An
interactive node waits for you, and an agent can declare that it waits on you with `pdo wait-user`.
An agent node's panel opens on its **Terminal** by default; the **Conversation** tab, beside it,
shows the agent's transcript read as a thread, newest at the bottom and followed live, the prompt
PDO gave folded at the top, the tool calls folded into one line each (« ✓ Bash · cat out.md +3 »),
PDO's own lines centred. A call the session never answered before the node ended reads
« no result ». The tab you pick is remembered for your account, on every browser
(Settings › Appearance › Node panel). A script node, or a harness whose transcript PDO does not
read, shows its terminal, the Conversation tab greyed with why. When the agent waits on a dialog
only its terminal shows, the thread offers « Open the terminal ». A **native question** of the
agent (Claude Code's `AskUserQuestion` dialog) shows as a card: each question with its options as
chips (one, or several for a multiple choice) and « Other, or add a note… » for your own answer;
« Submit answers » has PDO pick them in the dialog with the keys you would press, and the hook after
the tool lifts the wait. Answered here or at the terminal, the card then reads the answers; a
question no wait of PDO holds sends you to the terminal. The Transcript tab below keeps its own
order and the detail of every call. Right of the tabs, the session's tools (Import, Copy, Expand, Detach to
OS terminal) act on the tab on screen: under the Conversation, Copy takes the text selected in the
thread and Expand lifts the Conversation, its reply box with it, over the app; Detach to OS
terminal is the Terminal's only. Under the
Conversation (not the Terminal, where you type in the
terminal itself), a **reply box** sends the agent a
message (Ctrl+Enter), pasted and submitted into its session: it answers a wait, or is queued while
the agent works; either way it shows in the thread as typed, line breaks kept. A spectator of the
terminal replies too, without taking control.
A shell can be opened in any run's worktree. Drop a file on a running node's terminal to import it into the Run. Copy and paste, import: [terminal.md](reference/terminal.md).

Decisions: [ADR-0005](adr/0005-inline-xterm-over-os-spawn.md),
[ADR-0021](adr/0021-run-shell-open-session.md).

### Sandbox

Run nodes inside a container profile. PDO stages the harness home (credentials, settings) into the
sandbox at spawn and harvests transcripts back, so cost and stats still work. The image is yours.
The nodes call the daemon through the host gateway: keep it listening beyond `127.0.0.1` (its
default, all interfaces, does). They report back with the `pdo` of the machine, mounted in the
container: it must start in your image (Linux, same architecture, a glibc recent enough). The
preparation checks it, and fails the Run with the cause and the remedy when it does not.

Decisions: [ADR-0030](adr/0030-sandbox-execution-model.md),
[ADR-0031](adr/0031-sandbox-staging-profiles.md),
[ADR-0063](adr/0063-le-staging-sandbox-est-un-staging-set-par-harnais-rempli-au-spawn-du-noeud.md).

### Multi-repo runs

One run can work across several repositories: a primary one it writes to, and secondary ones given
to every node as snapshots, writable by default or read-only per repository.

Every node knows where its run started: an agent reads the source branch in its preamble and each
secondary's base branch on that repository's line; every node, agent or script, gets them in its
environment, `PDO_SOURCE_BRANCH` (the branch the launch named, else the default the run retained)
and `PDO_SECONDARY_BASE_BRANCHES` (one `alias=branch` line per secondary). A run cut from an
unnamed `HEAD` sets no `PDO_SOURCE_BRANCH`; a run without a secondary sets no
`PDO_SECONDARY_BASE_BRANCHES`. A script under `set -u` reads them as `${PDO_SOURCE_BRANCH:-}`.

Decisions: [ADR-0042](adr/0042-multi-repo-is-a-per-run-axis-secondaries-are-read-only-snapshots.md),
[ADR-0047](adr/0047-secondary-repos-are-writable-by-default-read-only-is-a-per-repo-opt-in.md).

### Guided tours

The app walks you through your first pipeline one step at a time, on the real UI and on a throwaway
tutorial repository.

Decisions: [ADR-0071](adr/0071-un-tour-pilote-la-vraie-ui-et-observe-le-vrai-etat.md).

### Page mounts

`pdo page mount <name> <directory>` serves a directory as real HTML under `/pages/<name>/`: agents
show you prototypes and reports through the instance, without a rebuild.

Decisions: [ADR-0066](adr/0066-les-page-mounts-servent-du-html-navigable-sur-geste-explicite.md).

### Service & in-app update

`pdo service install` installs a systemd user unit or a launchd agent, so PDO starts at boot and
keeps running after logout. When a new release is out, the version in the status bar says so
(`→ <version>`): click it to read what changed, then **Update** › **Update now**, and PDO updates
with your install method, refreshes the service unit without checking the port (`pdo service
refresh`, also yours to run after updating by hand) and reloads the page. Settings › General › Version & update shows the
installed and latest versions (read from the public repository's releases), your install method and
the command it runs. See [cli.md](reference/cli.md).

An update that breaks the instance undoes itself. Before the command runs, PDO keeps a snapshot of
its databases (its own and its extensions') and of the binary. The update only counts as done once
the restarted daemon answers in the new version, within 90 s. Otherwise PDO puts the previous binary
and its data back and restarts it. The waiting screen then says « Update failed · back on vY » with
the reason, and Version & update shows the attempt as « rolled back », with its log. Anything
written while the update command ran is lost on a rollback.

Decisions: [ADR-0019](adr/0019-persistent-daemon-service-unit.md).

## How PDO works

| Principle | Behavior | Reference |
| --- | --- | --- |
| Deterministic orchestration | Typed outputs and graph rules choose the next node | [ADR-0002](adr/0002-mechanical-conditionals-only.md), [ADR-0011](adr/0011-conditional-edges-and-loop-regions.md) |
| Typed artifacts | Each node emits validated frontmatter and a content body | [ADR-0020](adr/0020-archive-preserves-outputs.md) |
| Expert control | Interactive nodes wait for input and expose a live terminal | [ADR-0005](adr/0005-inline-xterm-over-os-spawn.md) |
| Deliberate autonomy | Only nodes placed in the pipeline can push, open PRs, or merge | [ADR-0012](adr/0012-triggers-and-trust-earned-autonomy.md) |
| Local agent setup | Sessions use your harness configuration and skills | [ADR-0045](adr/0045-un-harnais-se-declare-par-un-template-d-argv-les-capacites-remplissent-les-trous.md) |

See [CONTEXT.md](../CONTEXT.md) for the domain model and [`docs/adr/`](adr/) for every decision.
