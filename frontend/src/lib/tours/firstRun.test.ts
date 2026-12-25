import { load } from "js-yaml";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEditStore } from "../../pipeline/store/editStore";
import { fakeDaemon, Status, type FakeDaemon } from "../../test/daemon";
import { drawnPage, play, showTab, type DrawnPage, type Shot } from "../../test/storyboard";
import { copyBlockOf } from "../tour";
import { CARD_HEIGHT, CARD_WIDTH } from "../nodePlacement";
import { FIRST_RUN_TOUR as TOUR } from "./firstRun";

const NEVER = /\bStart\b|Mark (ready|complete)/;
const FORM = "run-name-input auto-name target-repo-input repo-browse-trigger pipeline-select run-agent-control run-skill-selector input-textarea launch-button";
const run = (id: string, name: string) => ({ run_id: id, name, pipeline_name: "tutorial-interactive", status: "running" });

let page: DrawnPage;
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("pdo.tour.identity", "k3x9");
  page = drawnPage("+left-tab-runs +new-run-button");
  page.runs = [run("r-old", "older")];
});
afterEach(() => {
  useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null } });
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const all = (...what: (string | (() => void))[]) => () => what.forEach((w) => (typeof w === "string" ? page.change(w) : w()));
const openForm = all(FORM.replace(/\S+/g, (id) => (/input/.test(id) ? `+${id}=` : `+${id}`)));
/** A Launch answers: the Run is in the list, and the form of the one who launched it is gone. */
const launched = (id: string, name: string, mine = true) => () => {
  page.runs = [run(id, name), ...page.runs];
  page.change(`+[data-run-row=${id}]`);
  if (!mine) return;
  page.launched = id;
  for (const field of FORM.split(" ")) if (document.querySelector(`[data-testid=${field}]`)) page.change(`-${field}`);
};
const openRun = (id: string) => () => showTab(id, `run-${id}`, { nodes: [{ id: "a1", name: "assistant" }], edges: [] });
/** The agent of my Run, on its second try: the release of the first one is no longer worth anything. */
const agent = (status: string, completion_released = false, name = "assistant") => () => {
  page.detail = {
    run_id: "r-new",
    nodes: { a1: { node_id: "a1", status, iter: 2, iterations: [{ iter: 1, completion_released: true }, { iter: 2, completion_released }] } },
    node_defs: [{ id: "s", name: "Start", node_type: "start" }, { id: "a1", name, node_type: "agent" }],
  };
};
const select = (id: string) => () => useEditStore.setState({ selection: { kind: "node", id } });
/** My Run is launched and open, its agent runs and the inspector shows it. */
const reading = all(launched("r-new", "my-first-run-k3x9"), openRun("r-new"), agent("running"), select("a1"), "+inspector-pane-run +session-tab-terminal +approve-btn-menu");

describe("First run", () => {
  it("follows a reader who hesitates, picks the wrong things, and shares the instance with a neighbour", () => {
    const { more } = play(TOUR, page, [
      ["", "intro"],
      ["Start", "open-new-run: Click New Run. | new-run-button |"],
      ["-new-run-button", "open-new-run: Open the Runs tab, then click New Run. | left-tab-runs |"],
      ["+new-run-button", "open-new-run: Click New Run. | new-run-button |"],
      [openForm, "name-run: Untick Auto, next to the Name field, then paste the name. | run-name-input, auto-name | (Next) · Previous · Copy"],
      ["run-name-input=__", "same"],
      ["run-name-input=my-first-run-k3x9", "= | = | Next · Previous · Copy"],
      ["Next", "browse-repo: Click the magnifier. | repo-browse-trigger | Previous"],
      ["+repo-browser-modal>repo-browse-entry[data-entry-name=pdo-tutorial]", "pick-repo: Click the pdo-tutorial row, then Select this folder. | around repo-browse-entry[data-entry-name=pdo-tutorial] | ="],
      ["-repo-browse-entry", "= | around repo-browser-modal | ="],
      ["-repo-browser-modal target-repo-input=/home/me/app +repo-valid", "= | around repo-browse-trigger | ="],
      ["-repo-valid target-repo-input=/tmp/pdo-tutorial", "same"],
      ["+repo-valid", "pick-pipeline: Pick tutorial-interactive, under Project pipelines. | around pipeline-select | ="],
      ["+pipeline-select-option-tutorial-interactive", "= | around pipeline-select-option-tutorial-interactive | ="],
      ["-pipeline-select-option-tutorial-interactive -pipeline-select +pipeline-select[data-pipeline-id=other]", "= | around pipeline-select[data-pipeline-id=other] | ="],
      ["-pipeline-select +pipeline-select[data-pipeline-id=tutorial-interactive]", "pick-profile: Choose Default instead of Inherit. | around run-agent-control | ="],
      ["+run-agent-control-popover>run-agent-control-choice-default", "= | around run-agent-control-choice-default | ="],
      ["-run-agent-control-popover -run-agent-control +run-agent-control[data-choice=inherit]", "= | around run-agent-control[data-choice=inherit] | ="],
      ["-run-agent-control +run-agent-control[data-choice=profile:default]", "add-skills: In the PDO folder, tick both skills. [ ] pdo-orchestrate [ ] pdo-interactive | around run-skill-selector | ="],
      ["+run-skill-selector-popover>run-skill-selector-folder-skf-pdo +run-skill-selector-option-pdo-orchestrate +run-skill-selector-option-pdo-interactive", "= | around run-skill-selector-folder-skf-pdo, run-skill-selector-option-pdo-orchestrate, run-skill-selector-option-pdo-interactive | ="],
      ["-run-skill-selector-option-pdo-orchestrate -run-skill-selector-option-pdo-interactive", "= | around run-skill-selector-folder-skf-pdo | ="],
      ["20s", "same"],
      ["-run-skill-selector-folder-skf-pdo", "= | around run-skill-selector-popover | ="],
      ["+run-skill-selector-popover>run-skill-selector-folder-skf-pdo +run-skill-selector-check-pdo-interactive[checked]", "add-skills: In the PDO folder, tick both skills. [ ] pdo-orchestrate [x] pdo-interactive | around run-skill-selector-folder-skf-pdo | ="],
      ["-run-skill-selector-popover -run-skill-selector-check-pdo-interactive", "add-skills: In the PDO folder, tick both skills. [ ] pdo-orchestrate [ ] pdo-interactive | around run-skill-selector | ="],
      ["+run-skill-selector-check-pdo-interactive[checked] +run-skill-selector-check-pdo-orchestrate[checked]", "write-prompt: Paste the prompt. | input-textarea | (Next) · Previous · Copy"],
      ["input-textarea=Say_hello", "= | = | Next · Previous · Copy"],
      ["Next", "launch: Click Run. | launch-button | Previous"],
      [launched("r-foreign", "my-first-run-zzzz", false), "same"],
      [all("-repo-valid", launched("r-new", "my-first-run-k3x9"), launched("r-later", "my-first-run-zzzz", false)), "find-run: Click `my-first-run-k3x9` in the list on the left. | [data-run-row=r-new] | Previous, off screen · Skip"],
      ["Previous", "launch: Launched: a worktree of the training repository was created, the node started in its own session, and the Run is in the list on the left. | nothing | Next"],
      ["Next", "find-run: Click `my-first-run-k3x9` in the list on the left. | [data-run-row=r-new] | Previous, off screen · Skip"],
      [openRun("r-foreign"), "same"],
      [all(openRun("r-new"), agent("running")), "find-run: Your Run, `my-first-run-k3x9`, is lit in the list on the left, and Launch already opened its tab. | = | Next · Previous, off screen · Skip"],
      ["Next", "open-node: Click the assistant node. | node assistant | Previous · Skip"],
      ["+inspector-pane-run +session-tab-terminal +approve-btn-menu", "same"],
      [select("other"), "same"],
      [select("a1"), "talk-to-agent: Click the Terminal tab: the panel opens on the conversation with the agent, and this first line goes in its terminal. | session-tab-terminal | Next · Previous · Skip · Copy"],
      ["+tmux-terminal", "talk-to-agent: Click in the terminal and paste the line, then press Enter. | tmux-terminal | ="],
      ["+interrupted-banner", "= | tmux-terminal, see interrupted-banner | ="],
      ["-interrupted-banner", "= | tmux-terminal | ="],
      ["Next", "release-completion: Open the menu of Approve ▾ and choose Auto-approve when ready. Approve itself completes the node now, with the outputs as they are — not for now. | approve-btn-menu | Previous · Skip"],
      ["+[role=menu][aria-label=Approve_options]>[role=menuitemcheckbox]", "= | around [role=menu][aria-label=Approve_options]>[role=menuitemcheckbox] | ="],
      [agent("running", true), "wait-for-node: The agent writes its output and completes. If the agent says it is waiting for you, tell it in the terminal above that it can finish now. [x] completion released [ ] node finished | around inspector-pane-run | ="],
      ["60s", "same"],
      ["+terminal-fullsize>term-expand", "= | around terminal-fullsize | ="],
      [agent("completed", true), "open-output: The terminal is still enlarged over the app, and the out row is under it. | term-expand | ="],
      ["+port-row[data-kind=output][data-port=out]", "same"],
      ["-terminal-fullsize", "open-output: Click out. | port-row[data-kind=output][data-port=out] | ="],
      ["+artifact-modal[data-port=out]", "open-output: This is what the agent wrote — the summary your prompt asked for, and the only thing the next node would have received. | around artifact-modal[data-port=out] | Next · Previous · Skip"],
      ["Next", "finished: my-first-run-k3x9, on the training repository `/tmp/pdo-tutorial`; assistant, one interactive node, released by you, finished `completed`; out, the markdown output it wrote, the only thing a next node would have received"],
    ], { never: NEVER });
    expect(more).toMatchObject({
      "name-run": ["A name you chose is easier to find in the list; the four characters at the end are this browser's, so yours stays apart from other people's on a shared instance."],
      "open-output": [
        "Click Collapse terminal, at the top right of its bar, to put it back in the inspector.",
        "It is the file the agent wrote — the summary your prompt asked for — and the only thing the next node would have received.",
        "Read it, then press Next.",
      ],
    });
  });

  it.each<[string, string, () => void, Shot[]]>([
    ["a refused Launch, even when a Run came out of it", "launch", all(openForm), [["", "launch: Click Run. | launch-button | Previous"],
      [all(launched("r-new", "mine"), "+launch-error:harness_not_found"), "stopped on launch: The Run could not be launched, harness not found | Your form is still open with everything filled."]]],
    ["a second play: the Run of the first one does not count", "launch", all(openForm, launched("r-before", "first try"), openForm), [["", "launch: Click Run. | launch-button | Previous"],
      [launched("r-new", "mine"), "find-run: Click `mine` in the list on the left. | [data-run-row=r-new] | Previous, off screen · Skip"]]],
    ["a second Launch from the replayed step", "launch", all(openForm), [["", "launch: Click Run. | launch-button | Previous"],
      [launched("r-new", "mine"), "find-run: Click `mine` in the list on the left. | [data-run-row=r-new] | Previous, off screen · Skip"],
      ["Previous", "launch: Launched: a worktree of the training repository was created, the node started in its own session, and the Run is in the list on the left. | nothing | Next"],
      [openForm, "= | launch-button | Next · Previous"],
      [launched("r-again", "my second"), "= | nothing | Next"],
      ["Next", "find-run: Click `my second` in the list on the left. | [data-run-row=r-again] | Previous, off screen · Skip"]]],
    ["skills the Run inherits", "add-skills", openForm, [["", "add-skills: In the PDO folder, tick both skills. [ ] pdo-orchestrate [ ] pdo-interactive | around run-skill-selector | Previous"],
      ["+run-skill-selector-popover>run-skill-selector-folder-skf-pdo +run-skill-selector-check-pdo-interactive[checked] +run-skill-selector-check-pdo-orchestrate[checked]", "write-prompt: Paste the prompt. | input-textarea | (Next) · Previous · Copy"]]],
    ["no Run of mine", "find-run", () => {}, [["", "find-run: Click your Run in the list on the left. | nothing | Skip"],
      ["14s", "same"],
      ["2s", "stopped on find-run: waited for your Run in the list on the left | The list may be filtered — clear the filters above it, or reopen the Runs tab."]]],
    ["the Run is not read yet, then has another agent", "open-node", all(launched("r-new", "mine"), openRun("r-new")), [["", "open-node: Click the agent node. | nothing | Previous · Skip"],
      [agent("running", false, "reviewer"), "open-node: Click the reviewer node. | node assistant | ="]]],
    ["the inspector already shows the node", "find-run", reading, [["", "find-run: Your Run, `my-first-run-k3x9`, is lit in the list on the left, and Launch already opened its tab. | [data-run-row=r-new] | Next · Skip"],
      ["Next", "open-node: The inspector on the right is already showing the assistant node — opening a Run selects the node it is running. | node assistant | Next · Previous · Skip"],
      ["Next", "talk-to-agent: Click the Terminal tab: the panel opens on the conversation with the agent, and this first line goes in its terminal. | session-tab-terminal | Next · Previous · Skip · Copy"]]],
    ["the session died at the release", "release-completion", reading, [["", "release-completion: Open the menu of Approve ▾ and choose Auto-approve when ready. Approve itself completes the node now, with the outputs as they are — not for now. | approve-btn-menu | Previous · Skip"],
      ["+interrupted-banner", "= | approve-btn-menu, see interrupted-banner | ="],
      [agent("completed"), "wait-for-node: The agent writes its output and completes. If the agent says it is waiting for you, tell it in the terminal above that it can finish now. [ ] completion released [x] node finished | around inspector-pane-run | Next · Previous · Skip"]]],
    ["a node nobody released", "wait-for-node", reading, [["", "wait-for-node: The agent writes its output and completes. If the agent says it is waiting for you, tell it in the terminal above that it can finish now. [ ] completion released, the node waits for it: choose Auto-approve when ready under Approve ▾ [ ] node finished | around inspector-pane-run | Previous · Skip"],
      ["Skip", expect.stringMatching(/^finished: my-first-run-k3x9, on the training repository `\/tmp\/pdo-tutorial`; assistant, one interactive node, guarded until a human releases it, still running;/)]]],
    ["a node that failed", "wait-for-node", reading, [["", "wait-for-node: The agent writes its output and completes. If the agent says it is waiting for you, tell it in the terminal above that it can finish now. [ ] completion released, the node waits for it: choose Auto-approve when ready under Approve ▾ [ ] node finished | around inspector-pane-run | Previous · Skip"],
      [agent("failed", true), "wait-for-node: The node ended without completing. [x] completion released [x] node finished (failed) | = | Next · Previous · Skip"],
      ["Next", "open-output: Click out. | nothing | Previous · Skip"],
      ["20s", "stopped on open-output: waited for the out row under Outputs | A node that failed or was stopped writes no output."]]],
    ["a tour skipped to its end", "open-output", all(reading, agent("stopped")), [["", "open-output: Click out. | nothing | Previous · Skip"],
      ["Skip", expect.stringMatching(/^finished: my-first-run-k3x9, on the training repository `\/tmp\/pdo-tutorial`; assistant, one interactive node, guarded until a human releases it, ended `stopped`;/)]]],
    ["a tour skipped before any Run", "open-output", () => {}, [["", "open-output: Click out. | nothing | Skip"],
      ["Skip", expect.stringMatching(/^finished: your Run, on the training repository `\/tmp\/pdo-tutorial`; the node, one interactive node, guarded until a human releases it, not opened;/)]]],
  ])("%s", (_, from, before, shots) => {
    before();
    play(TOUR, page, shots, { from, never: NEVER });
  });

  it("gives what to paste, opens the explorer where the repository is, and leaves Reopen live", () => {
    const only = (of: (step: (typeof TOUR.steps)[number]) => unknown) => Object.fromEntries(TOUR.steps.flatMap((step) => (of(step) ? [[step.id, of(step)]] : [])));
    const reopen = ['[data-testid="interrupted-reopen-btn"]'];
    expect({
      paste: only(copyBlockOf),
      explorer: only((step) => step.explorerStart),
      live: only((step) => step.explore),
      forever: only((step) => step.targetTimeoutMs === null && step.waitingNote),
      outro: TOUR.outro, // no button: the reader already is in the Run
    }).toEqual({
      paste: {
        "name-run": "my-first-run-k3x9",
        "write-prompt": "Add a line saying hello from PDO to notes.txt, then write a short summary of what you did in your output file.",
        "talk-to-agent": "I am done, please write your summary and finish.",
      },
      explorer: { "browse-repo": "/tmp", "pick-repo": "/tmp" },
      live: { "talk-to-agent": reopen, "release-completion": reopen },
      forever: { "wait-for-node": "Waiting for the node to finish · no time limit" },
      outro: { closing: "The Run stays in your list. Everything you saw here — the guard, the terminal, the output — is the same on every interactive node." },
    });
  });

  describe("prepares", () => {
    const REPO = "/tmp/pdo-tutorial";
    type Project = { id: string; name: string; members: string[] };
    type Told<T> = { body: T; path: string };
    /** A daemon that keeps what it is told. */
    const instance = (projects: Project[] = []) => {
      const pipelines: { id: string }[] = [];
      return fakeDaemon({
        "POST /repos/create": { path: REPO, created: true },
        "GET /pipelines": () => pipelines,
        "POST /pipelines": ({ body }: Told<{ name: string }>) => (pipelines.push({ id: body.name }), { id: body.name }),
        "PUT /pipelines/*": { ok: true },
        "PUT /pipelines/*/validation": { ok: true },
        "GET /projects": () => projects,
        "POST /projects": ({ body }: Told<Omit<Project, "id">>) => (projects.push({ id: "new", ...body }), projects.at(-1)),
        "POST /projects/*/members": ({ body }: Told<{ path: string }>) => ({ ...projects[0], members: [body.path] }),
      });
    };
    const prepare = () => Promise.all(TOUR.intro!.prepare.map((item) => item.run()));
    const writes = (daemon: FakeDaemon, only = /./) => daemon.asked(/^(?!GET)/).filter((line) => only.test(line));
    const VALIDATED = (id: string) => `PUT /pipelines/tutorial-interactive/validation {"kind":"projects","project_ids":["${id}"]}`;

    it("the repository, the pipeline and its project, once", async () => {
      const daemon = instance();
      await prepare();
      const [repo, created, project, written, validated, ...more] = writes(daemon);
      expect([repo.match(/"(parent|name|path)":"[^"]*"/g), created, project, validated, more]).toEqual([
        ['"parent":"/tmp"', '"name":"pdo-tutorial"', '"path":"README.md"', '"path":"notes.txt"'],
        'POST /pipelines {"name":"tutorial-interactive"}',
        `POST /projects {"name":"Tutorial","members":["${REPO}"]}`,
        VALIDATED("new"),
        [],
      ]);
      expect(localStorage.getItem("pdo.newRun.lastProject")).toBe("new"); // New Run opens on it
      const { files } = JSON.parse(repo.replace("POST /repos/create ", "")) as { files: { content: string }[] };
      expect(files.map((file) => file.content.split("\n")[0])).toEqual(["# pdo-tutorial", "Notes"]);

      const { yaml, prompts } = JSON.parse(written.replace("PUT /pipelines/tutorial-interactive ", ""));
      const { nodes, edges } = load(yaml) as { nodes: { id: string; view: { x: number; y: number } }[]; edges: unknown[] };
      expect({ nodes: nodes.map((node) => ({ ...node, view: undefined })), edges, prompted: Object.keys(prompts) }).toEqual({
        nodes: [
          { id: "start", name: "Start", type: "start", outputs: [{ name: "user_prompt" }] },
          { id: "assistant", name: "assistant", type: "agent", interactive: true, isolated_worktree: false, inputs: [{ name: "task" }], outputs: [{ name: "out", port_type: "markdown", instructions: "Summary of what you changed" }] },
          { id: "end", name: "End", type: "end", inputs: [{ name: "result" }] },
        ],
        edges: [
          { source: { node: "start", port: "user_prompt" }, target: { node: "assistant", port: "task" } },
          { source: { node: "assistant", port: "out" }, target: { node: "end", port: "result" } },
        ],
        prompted: ["assistant"],
      });
      const over = nodes.flatMap(({ id, view }, i) => nodes.slice(i + 1).filter((other) => Math.abs(other.view.x - view.x) < CARD_WIDTH && Math.abs(other.view.y - view.y) < CARD_HEIGHT).map((other) => `${other.id} on ${id}`));
      expect(over).toEqual([]);

      // Again: what is there stays as the reader left it.
      await prepare();
      expect(writes(daemon).slice(5)).toEqual([repo, VALIDATED("new")]);
      expect(daemon.unknown).toEqual([]);
    });

    it.each<[string, Project[], string[], string]>([
      ["prefers the one named Tutorial", [{ id: "sandbox", name: "Sandbox", members: [REPO] }, { id: "old", name: "Tutorial", members: [REPO] }], [], "old"],
      ["takes the one that holds the repository", [{ id: "home", name: "Home", members: ["/home/me"] }, { id: "sandbox", name: "Sandbox", members: [REPO] }], [], "sandbox"],
      ["gives the repository to an empty Tutorial", [{ id: "old", name: "Tutorial", members: [] }], [`POST /projects/old/members {"path":"${REPO}"}`], "old"],
    ])("a project: %s", async (_, projects, written, used) => {
      const daemon = instance(projects);
      await prepare();
      expect(writes(daemon, /project/)).toEqual([...written, VALIDATED(used)]);
      expect(localStorage.getItem("pdo.newRun.lastProject")).toBe(used);
    });

    it("the project, prepared alone, writes the pipeline before it validates it", async () => {
      const daemon = instance();
      await TOUR.intro!.prepare.at(-1)!.run();
      expect(writes(daemon).map((line) => line.split(" {")[0])).toEqual(["POST /projects", "POST /pipelines", "PUT /pipelines/tutorial-interactive", "PUT /pipelines/tutorial-interactive/validation"]);
    });

    it("each thing under its own words, while it is made, once it is there, and when it is not", () => {
      expect(TOUR.intro!.prepare.map((item) => [item.pending, item.ready, item.failureTitle])).toEqual([
        ["Training repository /tmp/pdo-tutorial…", "Training repository /tmp/pdo-tutorial ready", "The training repository could not be created"],
        ["Pipeline tutorial-interactive in the Library…", "Pipeline tutorial-interactive in the Library", "The training pipeline could not be created"],
        ["Project Tutorial, with the pipeline validated for it…", "Project Tutorial, with the pipeline validated for it", "The Tutorial project could not be prepared"],
      ]);
    });

    it("then says of a step without a button what it waits for", () => {
      expect(TOUR.steps.flatMap((step) => (step.advanceHint ? [`${step.id} ${step.advanceHint}`] : []))).toEqual([
        "find-run advances when the Run opens", "open-node advances when the inspector shows the node", "release-completion advances once released", "wait-for-node advances on its own", "open-output advances when the file opens",
      ]);
    });

    it("a pipeline another tab just created, and says why when the daemon refuses", async () => {
      const [repo, pipeline] = TOUR.intro!.prepare;
      const daemon = instance();
      daemon.on("POST /pipelines", new Status(409, { error: "already exists" }));
      await pipeline.run();
      expect(writes(daemon)).toHaveLength(1);
      daemon.on("POST /pipelines", new Status(400, { error: "the Library is read-only" }));
      await expect(pipeline.run()).rejects.toThrow("the Library is read-only");
      daemon.on("POST /repos/create", new Status(400, { error: `${REPO} exists and is not a git repository` }));
      await expect(repo.run()).rejects.toThrow(`${REPO} exists and is not a git repository`);
    });
  });
});
