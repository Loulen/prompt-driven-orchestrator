import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import type { RightPaneProps } from "../app/RightPane";
import { useGestureRightsStore } from "../run/store/gestureRightsStore";
import { resetDrafts } from "../run/store/draftStore";
import { resetUnreadable } from "../run/store/unreadableTranscripts";
import { useNodeLinkFocus } from "../run/store/nodeLinkFocus";
import { useRunSearchStore } from "../run/store/runSearchStore";
import { useTranscriptOrder } from "../run/store/transcriptOrderStore";
import { useNodeDurationMode } from "../run/store/nodeDurationModeStore";
import { resetArchivedSinceLoad } from "../run/store/runsList/archivedSinceLoad";
import type { NodeIO } from "../run/api/nodes";
import type { IterationInfo } from "../shared/generated/IterationInfo";
import type { NodeDefInfo } from "../shared/generated/NodeDefInfo";
import type { NodeState } from "../shared/generated/NodeState";
import type { RunState } from "../shared/generated/RunState";
import type { TranscriptEntry } from "../shared/generated/TranscriptEntry";
import type { TranscriptPage } from "../shared/generated/TranscriptPage";
import { resetExtensions } from "../shared/extensions/store";
import { resetActorsForTests } from "../shared/actors/store";
import { resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";
import { resetToasts } from "../shared/ui/toast";
import { pinTerminalPanel } from "./appearance";
import { type Asked, fakeDaemon } from "./daemon";
import NodePanelHost from "./NodePanelHost";
import { at, setClock } from "./clock";
import { settled } from "./hands";
import { seen } from "./seen";
import { layTerminalsOut } from "./terminals";

/**
 * A node of a Run on screen, as the app shows it: the right pane, its real terminals, its Run over a
 * daemon in memory. What the scenarios of `run/nodePanel*.test.tsx` share. The Run is `r1`, « Add a cart »;
 * its node on screen is `impl`, « Implement »; it is 10:00 on 1 December 2026.
 */
export const node = (over: Partial<NodeState> = {}): NodeState => ({
  node_id: "impl", status: "running", iter: 1, started_at: at("09:50"), completed_at: null, failure_reason: null, iterations: [], frontmatter_retries: 0, ...over,
});
/** The iteration `iter`: over, from `0<iter>:00` to two minutes later, unless `over` says otherwise. */
export const iteration = (iter: number, over: Partial<IterationInfo> = {}): IterationInfo => ({ iter, status: "completed", started_at: at(`0${iter}:00`), completed_at: at(`0${iter}:02:05`), ...over });
const def = (id: string, over: Partial<NodeDefInfo> = {}): NodeDefInfo => ({ id, node_type: "agent", view_x: null, view_y: null, inputs: [], outputs: [], ...over });

export interface Seed {
  node?: Partial<NodeState>;
  /** The installed extensions, as `GET /ext` lists them. */
  ext?: object[];
  def?: Partial<NodeDefInfo>;
  run?: Partial<RunState>;
  /** The I/O of the node, whatever the iteration, or by iteration. */
  io?: Partial<NodeIO> | ((iter: number) => Partial<NodeIO>);
  /** The transcript of an iteration. */
  transcript?: TranscriptEntry[] | ((iter: number) => TranscriptEntry[]);
  /** The refused gestures, `stop` or `resume_run`, by the sentence of the refusal. */
  denied?: Record<string, string>;
  props?: Partial<RightPaneProps>;
}
export const onOpenChildRun = vi.fn();
export let panel: ReturnType<typeof stand>;
export let terms: ReturnType<typeof layTerminalsOut>;
export let copied: string[];

function stand(seed: Seed) {
  const state = {
    run: {
      run_id: "r1", name: "Add a cart", pipeline_name: "ship", status: "running", input: null, started_at: at("09:45"), completed_at: null,
      nodes: { impl: node(seed.node), test: node({ node_id: "test", status: "pending", iter: 0, started_at: null }) },
      node_defs: [def("impl", { name: "Implement", ...seed.def }), def("test")],
      edges: [], loop_states: {}, foreach_states: {}, collection_states: {}, switch_states: {}, sandbox: "none", sessions_spawned: 1, target_repo: "/home/me/shop", ...seed.run,
    } as unknown as RunState,
    io: seed.io ?? {},
    transcript: seed.transcript ?? [],
    denied: seed.denied ?? {},
    prompts: { 1: "Add the cart.", 2: "Add the cart, again." } as Record<string, string>,
    children: [] as unknown[],
    pages: [] as unknown[],
  };
  const by = <T,>(value: T | ((iter: number) => T), { query }: Asked) => (typeof value === "function" ? (value as (iter: number) => T)(Number(query.iter)) : value);
  return Object.assign(fakeDaemon({
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { verb: { action: string } }[] }).operations.map(({ verb }) => {
        const sentence = state.denied[verb.action];
        return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
      }),
    }),
    "GET /pages": () => state.pages,
    "GET /ext": seed.ext ?? [],
    "GET /runs/*/children": () => ({ run_id: state.run.run_id, nodes: [{ node_id: "impl", children: state.children }] }),
    "GET /runs/*/nodes/*/prompt": ({ query }: Asked) => state.prompts[query.iter],
    "GET /runs/*/nodes/*/io": (asked: Asked) => ({ inputs: [], outputs: [], live: [], ...by(state.io as Partial<NodeIO>, asked) }),
    "GET /runs/*/nodes/*/transcript": (asked: Asked): TranscriptPage => {
      const all = by(state.transcript, asked);
      const [after, limit] = [Number(asked.query.after), Number(asked.query.limit)];
      return {
        available: true, harness: "claude", entries: all.slice(after, after + limit), total: all.length,
        messages: all.filter((e) => e.kind === "message").length, tool_calls: all.filter((e) => e.kind === "tool").length,
        ...(after + limit < all.length ? { next: after + limit } : {}),
      };
    },
    "POST /actors/display": ({ body }: Asked) => ({ displays: (body as { actors: { name?: string }[] }).actors.map(() => null) }),
    "GET /settings": { max_attachments_mb: { effective: 50 } },
    "GET /sessions/*/pty/access": null,
    "GET /runs/*/nodes/*/pane": { content: "", session_name: "", resumed: false, stale: false, source: "unavailable" },
    "GET /runs/*/nodes/*/retry/preview": { downstream: [], affected_count: 0, with_artifacts: [] },
    "POST /runs/*/nodes/*/retry": { ok: true, iter: 2, invalidated: [] },
    "POST /runs/*/nodes/*/start": { ok: true, iter: 1 },
    "POST /runs/*/nodes/*/stop": null,
    "GET /runs/*/nodes/*/transcript/tools/*": { input: "", diff: [], truncated: false, is_error: false },
    "POST /runs/*/nodes/*/reply": { ok: true, pilot_elsewhere: false },
    "POST /runs/*/nodes/*/native-question/answer": { ok: true },
    "PUT /actors/me/appearance": {},
    "POST /runs/*/nodes/*/release": { ok: true },
    "POST /runs/*/commands": { ok: true },
  }), { state });
}

export { at } from "./clock";
export { click, hint, key, press, settled, tab } from "./hands";

export function aroundEachPanel() {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem("pdo.poste", "poste-A");
    pinTerminalPanel();
    onOpenChildRun.mockClear();
    copied = [];
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text: string) => void copied.push(text) }, configurable: true });
  });
  afterEach(() => {
    cleanup();
    resetExtensions();
    resetToasts();
    resetActorsForTests();
    resetModalFrameMemory();
    resetArchivedSinceLoad();
    useGestureRightsStore.setState(useGestureRightsStore.getInitialState());
    useNodeDurationMode.setState(useNodeDurationMode.getInitialState());
    useTranscriptOrder.setState(useTranscriptOrder.getInitialState());
    useNodeLinkFocus.setState(useNodeLinkFocus.getInitialState());
    useRunSearchStore.setState(useRunSearchStore.getInitialState());
    resetDrafts();
    resetUnreadable();
    delete (navigator as { clipboard?: unknown }).clipboard;
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    expect(panel.unknown.join()).toBe("");
  });
}
type Loose<T> = T extends unknown ? Partial<T> : never;
/** Lines of a transcript, one after the other: `says` of a person or the agent, `calls` of a tool. */
export const says = (text: string, speaker: "agent" | "prompt" = "agent", over: Loose<TranscriptEntry> = {}) => ({ kind: "message", speaker, text, ...over }) as TranscriptEntry;
export const calls = (name: string, summary = "", over: Loose<TranscriptEntry> = {}) => ({ kind: "tool", name, summary, status: "ok", ...over }) as TranscriptEntry;
export const thread = (...entries: TranscriptEntry[]) => entries.map((entry, index) => ({ ...entry, index }));

/** Open the panel of `impl`, the daemon knowing `seed`. */
export async function open(seed: Seed = {}) {
  panel = stand(seed);
  setClock();
  terms = layTerminalsOut();
  // The app is there first: its event stream is open, the node is then chosen.
  let props: Partial<RightPaneProps> | null = null;
  const ui = () => <NodePanelHost run={panel.state.run} props={props && { onOpenChildRun, ...props }} />;
  const view = render(ui());
  await settled();
  const show = async (next = props) => ((props = next), view.rerender(ui()), settled());
  await show(seed.props ?? {});
  const change = (over: Partial<NodeState>) => {
    const { run } = panel.state;
    panel.state.run = { ...run, nodes: { ...run.nodes, impl: { ...run.nodes.impl!, ...over } } };
  };
  return {
    /** The node moves: the app read the Run again. */
    node: (over: Partial<NodeState>) => (change(over), show()),
    run: (over: Partial<RunState>) => ((panel.state.run = { ...panel.state.run, ...over }), show()),
    props: (over: Partial<RightPaneProps>) => show({ ...props, ...over }),
    /** No node is chosen any more. */
    close: () => show(null),
    /** Another node is chosen, then this one again. */
    reopen: async (over: Partial<NodeState> = {}) => (await show(null), change(over), show(seed.props ?? {})),
  };
}

/** Everything on screen, or in `root`, but the cells of a terminal. */
export function look(root: Element = document.body, titles = false) {
  const copy = root.cloneNode(true) as HTMLElement;
  // A copy forgets what its lists have chosen.
  const lists = root.querySelectorAll("select");
  copy.querySelectorAll("select").forEach((list, i) => (list.selectedIndex = lists[i].selectedIndex));
  // A field whose id is React's own is named by its label: the id changes from a run to the next.
  const fields = root.querySelectorAll<HTMLInputElement>("input, select, textarea");
  copy.querySelectorAll("input, select, textarea").forEach((field, i) => {
    const label = fields[i].labels?.[0]?.textContent;
    if (label && fields[i].id.includes("_r_") && !field.hasAttribute("aria-label")) field.setAttribute("aria-label", label.trim());
  });
  for (const cells of copy.querySelectorAll(".xterm")) cells.remove();
  return seen(copy, { titles });
}
export const part = (testId: string, titles = false) => {
  const el = screen.queryByTestId(testId);
  return el ? look(el, titles) : [`(no ${testId})`];
};
/** The verdicts and the banners between the header and the terminal. */
export const banners = (titles = false) => look(document.querySelector(".ri-banners")!, titles);
/** What the page asked the daemon to do. */
export const sent = () => panel.asked(/^(POST|PUT|DELETE) (?!\/authorize)/);
/** An event of the Run reaches the page. */
export const event = (kind: string, over: object = {}) => panel.emit({ type: "event", event: { run_id: "r1", kind, payload: {}, ...over } });
