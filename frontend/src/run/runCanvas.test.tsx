import { act, fireEvent, render, screen, within } from "@testing-library/react";
import type { Node } from "@xyflow/react";
import { useEffect, useMemo } from "react";
import { afterEach, expect, it } from "vitest";
import type { EditorPipelineDef } from "../pipeline/model/pipeline";
import { useCanvasNodePlay } from "../pipeline/store/useCanvasNodePlay";
import { loadCurrentActor, resetActorsForTests } from "../shared/actors/store";
import type { Actor } from "../shared/generated/Actor";
import type { RunState } from "../shared/generated/RunState";
import type { RunTranscriptHit } from "../shared/generated/RunTranscriptHit";
import Toaster from "../shared/ui/Toaster";
import { at } from "../test/clock";
import { type Asked, later, settle, Status } from "../test/daemon";
import { hint, key, press, settled, type } from "../test/hands";
import { aroundEachPart, daemon, sent, toasts } from "../test/parts";
import { undoes } from "../test/runs";
import { seen } from "../test/seen";
import { useEditStore } from "../pipeline/store/editStore";
import NodePlayRetryConfirm from "./components/NodePlayRetryConfirm";
import RunPresenceStack from "./components/RunPresenceStack";
import RunSearchHost from "./components/runSearch/RunSearchHost";
import RunSearchToggle from "./components/runSearch/RunSearchToggle";
import SearchMatchBadge from "./components/runSearch/SearchMatchBadge";
import { openRunSearch } from "./model/runSearch";
import { usePresences } from "./store/presences";
import { useOnHitChosen, useRunSearchStore } from "./store/runSearchStore";
import { useDaemonSocket } from "./store/useDaemonSocket";

/** What a Run adds to its canvas: the search over its transcripts, who else looks at it, the ▶ of its nodes. */
const NAMES: Record<string, string> = { ana: "Ana Lovelace", bob: "Bob Ray", cleo: "Cleo Diaz", dan: "Dan Brown", me: "Me Myself" };
aroundEachPart({
  "GET /runs/presences": { runs: [] },
  "GET /actors/me": { actor: { kind: "identified", namespace: "test", id: "me" }, display: { name: "Me Myself", avatar_url: null } },
  "POST /actors/display": ({ body }: Asked) => ({ displays: (body as { actors: { id: string }[] }).actors.map(({ id }) => (NAMES[id] ? { name: NAMES[id], avatar_url: null } : null)) }),
  "POST /runs/*/nodes/*/start": { ok: true, iter: 1 },
  "POST /runs/*/nodes/*/retry": { ok: true, iter: 2, invalidated: [] },
  "GET /runs/*/nodes/*/retry/preview": () => preview,
});
let preview: object;
let infoClosed = 0;
/** How often the inspector was sent back to the Run's side of the node. */
let turned = 0;
/** The inspector beside the canvas. */
function Inspector() {
  useOnHitChosen(() => void (turned += 1));
  return null;
}
afterEach(() => {
  resetActorsForTests();
  useRunSearchStore.setState(useRunSearchStore.getInitialState(), true);
});

const PIPELINE = { nodes: [{ id: "build", name: "Builder" }, { id: "review", name: "" }, { id: "deploy", name: "Deploy", on_demand: true }] } as unknown as EditorPipelineDef;
const a = (over: Partial<RunState> = {}) => ({ run_id: "r1", status: "running", nodes: {}, node_defs: [{ id: "build", name: "Builder" }, { id: "review", name: "" }], ...over }) as unknown as RunState;

function Canvas({ run, pipeline }: { run: RunState | null; pipeline?: EditorPipelineDef }) {
  useDaemonSocket();
  usePresences(run?.run_id ?? null);
  useEffect(() => void loadCurrentActor(), []);
  const { withPlay, nodePlay } = useCanvasNodePlay(pipeline, run);
  const cards = useMemo(() => PIPELINE.nodes.map((n) => withPlay({ id: n.id, data: {}, position: { x: 0, y: 0 } } as Node)), [withPlay]);
  return (
    <>
      {run && <RunSearchToggle runId={run.run_id} />}
      <RunSearchHost run={run} onCloseInfo={() => void (infoClosed += 1)} />
      {cards.map(({ id, data }) => (
        <article key={id} data-testid={id}>
          {id}
          <SearchMatchBadge nodeId={id} />
          {data.play !== undefined && (
            <button type="button" disabled={!!data.playRefused} title={data.playRefused as string} onClick={data.onPlay as () => void}>
              {`${data.play}`}
            </button>
          )}
        </article>
      ))}
      {run && <RunPresenceStack runId={run.run_id} />}
      <NodePlayRetryConfirm nodePlay={nodePlay} />
      <Toaster />
    </>
  );
}
let rerender: (ui: React.ReactElement) => void;
async function show(run: RunState | null = a(), pipeline?: EditorPipelineDef) {
  [{ rerender }, infoClosed] = [render(<Canvas run={run} pipeline={pipeline} />), 0];
  await settled();
}
const update = async (run: RunState | null, pipeline?: EditorPipelineDef) => (rerender(<Canvas run={run} pipeline={pipeline} />), settled());
const card = (id: string) => seen(screen.getByTestId(id), { titles: true }).join();

const said = (matched: string) => ({ before: "the ", matched, after: " here" });
const hits: RunTranscriptHit[] = [
  { node_id: "build", iter: 2, hit: { kind: "message", index: 4, speaker: "agent", snippet: said("debounce"), at: at("09:51") } },
  { node_id: "build", iter: 2, hit: { kind: "tool", index: 7, name: "Edit", snippet: said("debounce") } },
  { node_id: "build", iter: 3, hit: { kind: "message", index: 0, speaker: "prompt", snippet: said("Debounce") } },
  { node_id: "review", iter: 1, hit: { kind: "message", index: 0, speaker: "prompt", snippet: said("debounce") } },
];
const answer = { query: "debounce", hits, matched: 4, nodes: [{ node_id: "build", matched: 3 }, { node_id: "review", matched: 1 }], truncated: false, cancelled: false };
const panel = () => {
  const el = screen.queryByTestId("run-search-panel");
  return el && [...seen(el), ...[...el.querySelectorAll<HTMLElement>("[data-selected=true]")].map((hit) => `at ${hit.dataset.hit}`), ...[...el.querySelectorAll("mark")].map((m) => m.textContent)];
};
const box = () => screen.getByRole("textbox");
const searches = () => daemon.asked(/search/).map((line) => line.replace(/search-\w+/, "<window>"));

it("searches the transcripts of the Run: opened by its button, by the keys or from a transcript, closed the same way", async () => {
  await show();
  expect(panel()).toBeNull();
  expect(await hint(screen.getAllByRole("button")[0])).toEqual(["Search the Run's transcripts (⌘⇧F)"]);
  const opened: unknown[] = [];
  const keys = { "⌘⇧F": { key: "F", metaKey: true, shiftKey: true }, "Ctrl+Shift+F": { key: "f", ctrlKey: true, shiftKey: true }, "Ctrl+F": { key: "f", ctrlKey: true }, "with Alt": { key: "f", ctrlKey: true, shiftKey: true, altKey: true }, "Shift+F": { key: "F", shiftKey: true }, "⌘⇧G": { key: "g", metaKey: true, shiftKey: true } };
  for (const [name, init] of Object.entries(keys)) {
    const left = await key(init, window);
    opened.push([name, left, panel() !== null, panel() !== null && document.activeElement === box()]);
    if (panel()) await key(init, window);
    expect(panel()).toBeNull();
  }
  expect(opened).toEqual([
    ["⌘⇧F", false, true, true],
    ["Ctrl+Shift+F", false, true, true],
    ["Ctrl+F", true, false, false],
    ["with Alt", true, false, false],
    ["Shift+F", true, false, false],
    ["⌘⇧G", true, false, false],
  ]);
  await press("Search the Run's transcripts");
  expect(screen.getAllByRole("button")[0].getAttribute("aria-pressed")).toBe("true");
  await press("Search the Run's transcripts");
  expect(panel()).toBeNull();
  await act(async () => openRunSearch("r2"));
  expect(panel()).toBeNull();
  await act(async () => openRunSearch("r1"));
  expect(panel()).toEqual(["<search> {Search the Run's transcripts: (Search the messages and tool calls of this Run)} esc", "↑↓ choose · ↵ open in the node's Transcript · first 200 hits"]);
  await type(box(), "deb");
  await act(async () => openRunSearch("r1"));
  expect((box() as HTMLInputElement).value).toBe("deb");
  expect(await key({ key: "Escape" }, box())).toBe(false);
  expect(panel()).toBeNull();
  await press("Search the Run's transcripts");
  expect((box() as HTMLInputElement).value).toBe("");
  // Another Run on the canvas closes it.
  await update(a({ run_id: "r2" }));
  expect(panel()).toBeNull();
  await update(null);
  await key(keys["⌘⇧F"], window);
  expect([panel(), searches()]).toEqual([null, []]);
});

it("asks 250 ms after the last key, forgets the question before, and says what it found, node by node", async () => {
  const slow = later({ ...answer, query: "deb", hits: [], matched: 0, nodes: [] });
  daemon.on("GET /runs/*/transcripts/search", slow.answer);
  await show();
  await press("Search the Run's transcripts");
  fireEvent.change(box(), { target: { value: " deb " } });
  await settle(249);
  expect(searches()).toEqual([]);
  await settle(1);
  expect([searches(), panel()]).toEqual([
    ["GET /runs/r1/transcripts/search?q=deb&client=<window>"],
    ["<search> {Search the Run's transcripts: deb } esc", "Searching…", "↑↓ choose · ↵ open in the node's Transcript · first 200 hits"],
  ]);
  const next = later(answer);
  daemon.on("GET /runs/*/transcripts/search", next.answer);
  await type(box(), "debounce");
  await settle(250);
  slow.release();
  await settled();
  expect(panel()).toEqual(["<search> {Search the Run's transcripts: debounce} esc", "Searching…", "↑↓ choose · ↵ open in the node's Transcript · first 200 hits"]);
  next.release();
  await settled();
  expect([searches(), panel(), PIPELINE.nodes.map((n) => card(n.id))]).toEqual([
    ["GET /runs/r1/transcripts/search?q=deb&client=<window>", "GET /runs/r1/transcripts/search?q=debounce&client=<window>"],
    [
      "<search> {Search the Run's transcripts: debounce} 4 in 2 nodes esc",
      "<box> Builder <repeat> Iteration 2",
      "[<bot> the debounce here 09:51:00] [<wrench> Edit the debounce here]",
      "<box> Builder <repeat> Iteration 3",
      "[<user> the Debounce here]",
      "<box> review <repeat> Iteration 1",
      "[<user> the debounce here]",
      "↑↓ choose · ↵ open in the node's Transcript · first 200 hits",
      "at 0",
      "debounce",
      "debounce",
      "Debounce",
      "debounce",
    ],
    ["build3‹3 entries match the search›", "review1‹1 entry matches the search›", "deploy"],
  ]);
  // A new question keeps the last answer, pale, until its own.
  const more = later({ ...answer, matched: 412, truncated: true });
  daemon.on("GET /runs/*/transcripts/search", more.answer);
  await type(box(), "debounced");
  const pale = () => screen.getByTestId("run-search-results").dataset.stale;
  expect([pale(), panel()!.length > 5]).toEqual([undefined, true]);
  await settle(250);
  expect([pale(), panel()!.length > 5]).toEqual(["true", true]);
  more.release();
  await settled();
  expect([pale(), panel()!.filter((line) => /412/.test(line))]).toEqual([
    undefined,
    ["<search> {Search the Run's transcripts: debounced} 412 in 2 nodes esc", "↑↓ choose · ↵ open in the node's Transcript · first 200 hits of 412"],
  ]);
  daemon.on("GET /runs/*/transcripts/search", { ...answer, query: "one", hits: hits.slice(0, 1), matched: 1, nodes: [{ node_id: "build", matched: 1 }] });
  await type(box(), "one");
  await settle(300);
  expect(panel()![0]).toBe("<search> {Search the Run's transcripts: one} 1 in 1 node esc");
  // The daemon drops the question before by the name of the window: always the same.
  expect(new Set(daemon.asked(/search/).map((line) => /search-\w+/.exec(line)![0])).size).toBe(1);
  daemon.on("GET /runs/*/transcripts/search", { ...answer, query: "zzz", hits: [], matched: 0, nodes: [] });
  await type(box(), "zzz");
  await settle(300);
  expect([panel(), card("build")]).toEqual([
    ["<search> {Search the Run's transcripts: zzz} 0 in 0 nodes esc", "No match for « zzz » in the transcripts of this Run.", "↑↓ choose · ↵ open in the node's Transcript · first 200 hits"],
    "build",
  ]);
  daemon.on("GET /runs/*/transcripts/search", new Status(400, { error: "the query is longer than 200 characters" }));
  await type(box(), "z".repeat(3));
  await type(box(), "zz");
  await settle(300);
  expect([panel(), toasts()]).toEqual([
    ["<search> {Search the Run's transcripts: zz} esc", "the query is longer than 200 characters", "↑↓ choose · ↵ open in the node's Transcript · first 200 hits"],
    [],
  ]);
  await type(box(), "  ");
  await settle(300);
  expect(panel()).toEqual(["<search> {Search the Run's transcripts: } esc", "↑↓ choose · ↵ open in the node's Transcript · first 200 hits"]);
  daemon.on("GET /runs/*/transcripts/search", answer);
  await type(box(), "debounce");
  await settle(300);
  expect(card("review")).toContain("1");
  await key({ key: "Escape" }, box());
  expect(card("review")).toBe("review");
});

it("chooses a hit with the arrows and Enter, or by a click: its node opens, the search stays", async () => {
  daemon.on("GET /runs/*/transcripts/search", answer);
  const scrolled: string[] = [];
  Element.prototype.scrollIntoView = function (this: HTMLElement, options) {
    scrolled.push(`${this.dataset.hit} ${JSON.stringify(options)}`);
  };
  await show();
  await press("Search the Run's transcripts");
  await key({ key: "Enter" }, box());
  await key({ key: "ArrowDown" }, box());
  await type(box(), "debounce");
  await settle(300);
  turned = 0;
  const inspector = render(<Inspector />);
  const chosen = () => {
    const { focus } = useRunSearchStore.getState();
    const { kind, id } = useEditStore.getState().selection;
    return [panel()!.filter((line) => line.startsWith("at ")).join(), `${kind} ${id}`, focus && `${focus.runId} ${focus.nodeId} ${focus.iter} ${focus.index}`, infoClosed];
  };
  const steps: unknown[] = [chosen()];
  for (const [name, count] of [["ArrowUp", 1], ["ArrowDown", 2], ["Enter", 1], ["ArrowDown", 5], ["Enter", 1]] as const) {
    const left = [];
    for (let i = 0; i < count; i++) left.push(await key({ key: name }, box()));
    expect(left).toEqual(left.map(() => false));
    steps.push([`${name} ${count}`, ...chosen()]);
  }
  expect(await key({ key: "a" }, box())).toBe(true);
  const second = screen.getAllByTestId("run-search-hit")[1];
  fireEvent.mouseEnter(second);
  steps.push(["hover 1", ...chosen()]);
  fireEvent.click(second);
  steps.push(["click 1", ...chosen()]);
  expect(steps).toEqual([
    ["at 0", "none null", null, 0],
    ["ArrowUp 1", "at 0", "none null", null, 0],
    ["ArrowDown 2", "at 2", "none null", null, 0],
    ["Enter 1", "at 2", "node build", "r1 build 3 0", 1],
    ["ArrowDown 5", "at 3", "node build", "r1 build 3 0", 1],
    ["Enter 1", "at 3", "node review", "r1 review 1 0", 2],
    ["hover 1", "at 1", "node review", "r1 review 1 0", 2],
    ["click 1", "at 1", "node build", "r1 build 2 7", 3],
  ]);
  // The inspector follows each choice, not one made before it opened.
  expect(turned).toBe(3);
  inspector.unmount();
  render(<Inspector />);
  expect(turned).toBe(3);
  expect(scrolled).toEqual(["1 {\"block\":\"nearest\"}", "2 {\"block\":\"nearest\"}", "3 {\"block\":\"nearest\"}", "1 {\"block\":\"nearest\"}"]);
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
});

it("shows who else has the Run open, three then a count, and never the person themselves", async () => {
  const who = (id: string): Actor => ({ kind: "identified", namespace: "test", id });
  const here = (run_id: string, ...ids: string[]) => daemon.emit({ type: "presence_arrived", run_id, presences: ids.map((id) => ({ actor: who(id), since: at("09:59") })) });
  const stack = () => {
    const el = screen.queryByTestId("run-presence");
    return el && [...seen(el, { titles: true }), ...[...el.querySelectorAll("[aria-label]")].map((one) => `${one.getAttribute("aria-label")} ‹${one.getAttribute("title") ?? ""}›`)];
  };
  await show();
  await here("r1", "me");
  expect(stack()).toBeNull();
  await here("r2", "ana");
  expect(stack()).toBeNull();
  await here("r1", "me", "ana", "x-1");
  await settled();
  expect(stack()).toEqual([
    "<eye: Here now> AL‹Ana Lovelace · Viewing now› X(‹x-1 (test) · Viewing now›‹Here now · 2›",
    "Here now ‹›",
    "Ana Lovelace · Viewing now ‹Ana Lovelace · Viewing now›",
    "x-1 (test) · Viewing now ‹x-1 (test) · Viewing now›",
  ]);
  await here("r1", "ana", "bob", "me", "cleo", "dan");
  await settled();
  expect(stack()).toEqual([
    "<eye: Here now> AL‹Ana Lovelace · Viewing now› BR‹Bob Ray · Viewing now› CD‹Cleo Diaz · Viewing now› +1‹Dan Brown · Viewing now›‹Here now · 4›",
    "Here now ‹›",
    "Ana Lovelace · Viewing now ‹Ana Lovelace · Viewing now›",
    "Bob Ray · Viewing now ‹Bob Ray · Viewing now›",
    "Cleo Diaz · Viewing now ‹Cleo Diaz · Viewing now›",
    "1 more: Dan Brown ‹Dan Brown · Viewing now›",
  ]);
  await update(a({ run_id: "r2" }));
  expect(stack()![0]).toContain("Here now");
  await daemon.emit({ type: "presence_left", run_id: "r2", presences: [] });
  expect(stack()).toBeNull();
});

it("a node not launched starts, a skipped one retries: at once, or after a word when it undoes something (ADR-0086, CORE-206)", async () => {
  preview = undoes();
  const nodes = (status: string) => ({ build: { status: "completed" }, review: { status } }) as unknown as RunState["nodes"];
  const offers: Record<string, unknown> = {};
  await show(null, PIPELINE);
  offers["a template, on no Run"] = PIPELINE.nodes.map((n) => card(n.id)).join(" ");
  for (const status of ["running", "completed", "failed", "halted", "awaiting_user", "archived"] as const) {
    await update(a({ status, nodes: nodes("skipped") }), PIPELINE);
    offers[status] = PIPELINE.nodes.map((n) => card(n.id)).join(" ");
  }
  expect(offers).toEqual({
    "a template, on no Run": "build review deploy",
    "running": "build review[retry] deploy[start]",
    "completed": "build review[retry] deploy[start]",
    "failed": "build review[retry] deploy[start]",
    "halted": "build review[retry] deploy[start]",
    "awaiting_user": "build review[retry] deploy[start]",
    "archived": "build review deploy",
  });
  // On demand or not: skipped, it retries; launched already, it offers nothing.
  const launched: Record<string, string> = {};
  for (const status of ["pending", "skipped", "running", "completed", "failed"]) {
    await update(a({ nodes: { ...nodes(status), deploy: { status } } as unknown as RunState["nodes"] }), PIPELINE);
    launched[status] = PIPELINE.nodes.slice(1).map((n) => card(n.id)).join(" ");
  }
  expect(launched).toEqual({
    "pending": "review deploy[start]",
    "skipped": "review[retry] deploy[retry]",
    "running": "review deploy",
    "completed": "review deploy",
    "failed": "review deploy",
  });
  await update(a({ nodes: nodes("skipped") }), PIPELINE);
  const play = async (id: string) => (fireEvent.click(within(screen.getByTestId(id)).getByRole("button")), settled());
  const dialog = () => ((el) => el && [...seen(el), el.querySelector(".d-btn--danger")?.textContent])(screen.queryByRole("dialog"));
  await play("deploy");
  await play("review");
  expect([dialog(), sent()]).toEqual([null, ["POST /runs/r1/nodes/deploy/start", "POST /runs/r1/nodes/review/retry"]]);
  // Asked too when it ends an agent at work after it, which has written nothing yet (CORE-715).
  preview = undoes(0, "deploy 1");
  await play("review");
  expect(dialog()!.slice(2, 4)).toEqual(["Ends 1 downstream session", "review"]);
  await press("Cancel");
  preview = undoes(2);
  await play("review");
  expect(dialog()).toEqual(["Retry node review?", "[100%] [<maximize2> Expand] [<x> Close]", "Resets 2 downstream nodes", "review", "[Cancel] [Retry]", "Retry"]);
  await press("Cancel");
  expect([dialog(), sent().length]).toEqual([null, 2]);
  await play("review");
  await press("Retry");
  expect([dialog(), sent()]).toEqual([null, ["POST /runs/r1/nodes/deploy/start", "POST /runs/r1/nodes/review/retry", "POST /runs/r1/nodes/review/retry"]]);
  preview = undoes();
  daemon.on("POST /runs/*/nodes/*/retry", new Status(409, { error: "resume the run first" }));
  daemon.on("POST /runs/*/nodes/*/start", new Status(409, { error: "the run is archived" }));
  await play("review");
  await play("deploy");
  expect(toasts()).toEqual(["<circle-alert> Retrying node failed: resume the run first [<x> Dismiss]", "<circle-alert> Starting node failed: the run is archived [<x> Dismiss]"]);
  preview = new Status(500, { error: "no preview" });
  await play("review");
  expect([toasts(), sent().length]).toEqual([
    [
      "<circle-alert> Retrying node failed: resume the run first [<x> Dismiss]",
      "<circle-alert> Starting node failed: the run is archived [<x> Dismiss]",
      "<circle-alert> Retry refused — no preview [<x> Dismiss]",
    ],
    5,
  ]);
});

it("greys the ▶ the caller may not press, with the reason: nothing before the answer, nor from the answer of another moment", async () => {
  const cards = () => PIPELINE.nodes.map((n) => card(n.id));
  const nodes = (status: string) => ({ build: { status: "completed" }, review: { status } }) as unknown as RunState["nodes"];
  const asked = () => daemon.asked(/authorize/).length;
  const first = later({ decisions: [{ decision: "deny", reason: "policy", sentence: "Not yet." }, { decision: "allow" }] });
  daemon.on("POST /authorize", first.answer);
  await show(a({ nodes: nodes("skipped") }), PIPELINE);
  expect([cards(), daemon.asked(/authorize/)]).toEqual([
    ["build", "review[retry]", "deploy[start]"],
    [
      "POST /authorize {\"operations\":[{\"resource\":\"node\",\"verb\":{\"action\":\"retry\"},\"target\":\"r1/review\"},{\"resource\":\"node\",\"verb\":{\"action\":\"start\"},\"target\":\"r1/deploy\"}]}",
    ],
  ]);
  // The Run read again, the same ▶: what was answered stays.
  first.release();
  await settled();
  expect(cards()).toEqual(["build", "review[off retry]‹Not yet.›", "deploy[start]"]);
  const second = later({ decisions: [{ decision: "deny", reason: "policy", sentence: "You can't start nodes in Shop." }] });
  daemon.on("POST /authorize", second.answer);
  await update(a({ nodes: nodes("completed") }), PIPELINE);
  expect(cards()).toEqual(["build", "review", "deploy[start]"]);
  second.release();
  await settled();
  expect(cards()).toEqual(["build", "review", "deploy[off start]‹You can't start nodes in Shop.›"]);
  fireEvent.click(within(screen.getByTestId("deploy")).getByRole("button"));
  await settled();
  expect(sent()).toEqual([]);
  daemon.on("POST /authorize", new Status(500));
  await update(a({ run_id: "r2", nodes: nodes("completed") }), PIPELINE);
  expect(cards()).toEqual(["build", "review", "deploy[start]"]);
  const late = later({ decisions: [{ decision: "deny", reason: "policy", sentence: "Too late." }] });
  daemon.on("POST /authorize", late.answer);
  await update(a({ run_id: "r3", nodes: nodes("completed") }), PIPELINE);
  daemon.on("POST /authorize", { decisions: [{ decision: "allow" }] });
  const before = asked();
  await update(a({ run_id: "r4", nodes: nodes("completed") }), PIPELINE);
  late.release();
  await settled();
  expect([cards()[2], asked() - before]).toEqual(["deploy[start]", 1]);
  // Nothing to play, nothing asked.
  await update(a({ run_id: "r5", status: "archived" }), PIPELINE);
  await update(null, PIPELINE);
  expect(asked() - before).toBe(1);
});
