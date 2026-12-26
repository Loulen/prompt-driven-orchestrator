import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ComponentProps } from "react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import { resetAppearance } from "../hooks/useAppearance";
import { resetPanelCollapse } from "../hooks/usePanelCollapse";
import type { NodeIO } from "../run/api/nodes";
import type ChatModePage from "../run/components/chat/ChatModePage";
import { resetDrafts } from "../run/store/draftStore";
import { useGestureRightsStore } from "../run/store/gestureRightsStore";
import { forgetArtifactReads } from "../run/store/useArtifactText";
import type { IterationInfo } from "../shared/generated/IterationInfo";
import type { LiveArtifactIO } from "../shared/generated/LiveArtifactIO";
import type { NodeState } from "../shared/generated/NodeState";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import type { RunState } from "../shared/generated/RunState";
import type { TranscriptEntry } from "../shared/generated/TranscriptEntry";
import type { TranscriptPage } from "../shared/generated/TranscriptPage";
import { resetToasts } from "../shared/ui/toast";
import ChatPageHost from "./ChatPageHost";
import { at, setClock } from "./clock";
import { type Asked, fakeDaemon } from "./daemon";
import { settled } from "./hands";
import { calls, look, says, thread } from "./nodePanel";
import { layTerminalsOut } from "./terminals";

/**
 * A Run on screen in the Mode Chat, over a daemon in memory: what the scenarios of `run/chat*.test.tsx`
 * share. The Run is `r1`, « Nightly », of the pipeline `ship`; Analyst and Reviewer took turns in a loop,
 * Reviewer is at work on its second lap, Writer has not started. It is 10:00 on 1 December 2026.
 */
export { at } from "./clock";
export { click, hint, key, press, settled, type } from "./hands";
export { calls, look, says, thread } from "./nodePanel";

type Lap = [status: NodeStatus, start: string | null, end?: string, over?: Partial<IterationInfo>];
/** A node and the laps it ran; its own state is its last lap's. */
export const ran = (node_id: string, laps: Lap[], over: Partial<NodeState> = {}): NodeState => {
  const iterations = laps.map(([status, start, end, more], i) => ({ iter: i + 1, status, started_at: start && at(start), completed_at: end ? at(end) : null, ...more }) as IterationInfo);
  const last = iterations.at(-1);
  return { node_id, harness: "claude", status: last?.status ?? "pending", iter: laps.length, started_at: last?.started_at ?? null, completed_at: last?.completed_at ?? null, failure_reason: null, frontmatter_retries: 0, iterations, ...over } as NodeState;
};
export const analyst = () => ran("analyst", [["completed", "09:00", "09:10"], ["completed", "09:20", "09:30"]]);
export const reviewer = (over: Partial<NodeState> = {}) => ran("reviewer", [["completed", "09:11", "09:19", { interactive: true }], ["running", "09:31", undefined, { interactive: true }]], over);
export const chatRun = (nodes: NodeState[] = [analyst(), reviewer()], over: Partial<RunState> = {}): RunState =>
  ({
    run_id: "r1", name: "Nightly", pipeline_name: "ship", status: "running", input: null, started_at: at("08:59"), completed_at: null,
    nodes: Object.fromEntries(nodes.map((n) => [n.node_id, n])),
    node_defs: ["analyst", "reviewer", "writer"].map((id) => ({ id, name: id[0].toUpperCase() + id.slice(1), node_type: "agent", inputs: [], outputs: [] })),
    edges: [], loop_states: {}, sandbox: "none", ...over,
  }) as unknown as RunState;

/** A live artifact of `node/iter`, written at `clock`: its file, `live/<name>.md`. */
export const live = (where: string, name: string, clock = "09:50", over: Partial<LiveArtifactIO> = {}): LiveArtifactIO => {
  const path = `${where.replace("/", "/iter-")}/live/${name}.md`;
  return { name, port_type: "markdown", declared: false, path, files: [{ path, exists: true, size: 10, frontmatter: null }], schema_warnings: [], updated_at: at(clock), ...over };
};
/** The block of a component, as an agent writes it. */
export const block = (source: string) => `\`\`\`openui\nroot = ${source}\n\`\`\``;

/** What the daemon holds: each key is `node/iter`, a file is its path. */
export interface Held {
  transcripts: Record<string, TranscriptEntry[]>;
  io: Record<string, Partial<NodeIO>>;
  files: Record<string, string>;
  /** The refused gestures, by the sentence of the refusal. */
  denied: Record<string, string>;
}
export let chat: ReturnType<typeof stand>;
export let terms: ReturnType<typeof layTerminalsOut>;
let laidOut = false;
export const onOpenCanvas = vi.fn();
export const onSelectNode = vi.fn();

function stand(held: Partial<Held>) {
  const state: Held = {
    transcripts: Object.fromEntries(["analyst/1", "reviewer/1", "analyst/2", "reviewer/2"].map((lap) => [lap, thread(says(`Brief of ${lap}`, "prompt"), says(`${lap} here`))])),
    io: {}, files: {}, denied: {}, ...structuredClone(held),
  };
  const lap = ({ path, query }: Asked) => `${path.split("/")[4]}/${query.iter}`;
  return Object.assign(fakeDaemon({
    "GET /ext": [],
    "GET /actors/me/appearance": { appearance: null },
    "PUT /actors/me/appearance": ({ body }: Asked) => ({ appearance: body }),
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { verb: { action: string } }[] }).operations.map(({ verb }) => {
        const sentence = state.denied[verb.action];
        return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
      }),
    }),
    "GET /runs/*/nodes/*/prompt": "",
    "GET /runs/*/nodes/*/io": (asked: Asked) => ({ inputs: [], outputs: [], live: [], ...state.io[lap(asked)] }),
    "GET /runs/*/artifact": ({ query }: Asked) => state.files[query.path] ?? "",
    "GET /runs/*/nodes/*/transcript": (asked: Asked): TranscriptPage => {
      const all = state.transcripts[lap(asked)] ?? [];
      const [after, limit] = [Number(asked.query.after), Number(asked.query.limit)];
      return { available: true, harness: "claude", entries: all.slice(after, after + limit), total: all.length, messages: all.filter((e) => e.kind === "message").length, tool_calls: 0, ...(after + limit < all.length ? { next: after + limit } : {}) };
    },
    "GET /sessions/*/pty/access": null,
    "GET /settings": { max_attachments_mb: { effective: 50 } },
    "GET /runs/*/nodes/*/pane": { content: "", session_name: "", resumed: false, stale: false, source: "unavailable" },
    "POST /runs/*/nodes/*/reply": { ok: true, iter: 1, resumed: false, pilot_elsewhere: false },
    "POST /runs/*/nodes/*/input": { ok: true, iter: 1 },
    "POST /runs/*/nodes/*/input/take": { ok: true, iter: 1, text: "" },
  }), { state });
}

export function aroundEachChat() {
  const width = window.innerWidth;
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem("pdo.poste", "poste-A");
    onOpenCanvas.mockClear();
    onSelectNode.mockClear();
  });
  afterEach(async () => {
    cleanup();
    // An open terminal gives its input back as the page goes.
    if (vi.isFakeTimers()) await settled();
    resetToasts();
    resetDrafts();
    resetAppearance();
    resetPanelCollapse();
    forgetArtifactReads();
    useGestureRightsStore.setState(useGestureRightsStore.getInitialState());
    window.innerWidth = width;
    laidOut = false;
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    expect(chat.unknown.join()).toBe("");
  });
}

type PageProps = Partial<ComponentProps<typeof ChatModePage>>;
/** Open the page on `run`, the daemon holding `held`; `draw` lays its thread out. */
export async function openChat(run: RunState | null = chatRun(), held: Partial<Held> = {}, first: PageProps = {}, draw?: () => void) {
  chat = stand(held);
  setClock();
  if (!laidOut) terms = layTerminalsOut();
  laidOut = true;
  draw?.();
  let props: ComponentProps<typeof ChatModePage> = { run, selectedNodeId: null, runsPane: "the Runs", onOpenCanvas, onSelectNode, ...first };
  const view = render(<ChatPageHost {...props} />);
  await settled();
  const show = async (next: PageProps) => ((props = { ...props, ...next }), view.rerender(<ChatPageHost {...props} />), settled());
  return {
    show,
    close: async () => (view.unmount(), settled()),
    /** The app read the Run again: these nodes moved. */
    nodes: (...nodes: NodeState[]) => show({ run: { ...props.run!, nodes: { ...props.run!.nodes, ...Object.fromEntries(nodes.map((n) => [n.node_id, n])) } } }),
  };
}

/** What a part of the page says, its hovers with `titles`. */
export const zone = (testId: string, titles = false) => {
  const el = screen.queryByTestId(testId);
  return el ? look(el, titles) : [`(no ${testId})`];
};
export const sent = () => chat.asked(/^(POST|PUT|DELETE) (?!\/authorize)/);
export const reads = () => chat.asked(/transcript\?/).map((r) => r.replace(/.*nodes\/(\w+)\/transcript\?iter=(\d+)&after=(\d+)&limit=(\d+)/, "$1/$2 from $3 for $4"));
export const lap = (key: string) => document.querySelector<HTMLElement>(`[data-section="${key}"]`)!;
/** The person writes in the Réponse box. */
export const write = async (text: string) => (fireEvent.change(screen.getByTestId("reply-input"), { target: { value: text } }), settled());
/** The daemon says a call the agent is in. */
export const atWork = (...before: TranscriptEntry[]) => thread(...before, calls("Bash", "npm test", { status: "pending" }));

/**
 * The thread as a browser lays it out: a pane of 500 px; the Run's start is 40 px high, the band of a
 * section 30, a skeleton 600, a row 100 unless `heights` says otherwise by what it says. The browser's own
 * scroll event comes after each move, the size of the thread is told to who observes it.
 */
export function drawThread(heights: Record<string, number> = {}) {
  const PANE = 500;
  let pane = PANE;
  const tops = new WeakMap<Element, number>();
  const isPane = (el: Element) => el.getAttribute("data-testid") === "conversation-scroll";
  const own = (row: Element) => {
    const texts = Object.keys(heights);
    return (texts.length > 0 && heights[texts.find((text) => row.textContent?.includes(text)) ?? ""]) || 100;
  };
  const sizeOf = (el: Element): number => {
    if (el.matches("[data-section]")) return 30 + [...(el.querySelector(":scope > .chat-node__body")?.children ?? [])].reduce((sum, row) => sum + own(row), el.querySelector(":scope > .chat-node__loading") ? 600 : 0);
    return el.matches("[data-anchor], .chat-thread__note") ? 40 : own(el);
  };
  const before = (el: Element) => {
    let sum = 0;
    for (let prev = el.previousElementSibling; prev; prev = prev.previousElementSibling) sum += sizeOf(prev);
    return sum;
  };
  const list = () => screen.getByTestId("chat-thread-list");
  const height = (el: Element) => [...(el.querySelector("[data-testid=chat-thread-list]")?.children ?? [])].reduce((sum, child) => sum + sizeOf(child), 0);
  /** Where an element starts in the thread. */
  const place = (el: Element): number | null => {
    if (el.parentElement?.matches("[data-testid=chat-thread-list]")) return before(el);
    if (el.parentElement?.matches(".chat-node__body")) return before(el.closest("[data-section]")!) + 30 + before(el);
    return null;
  };
  const clamp = (el: Element, top: number) => Math.max(0, Math.min(top, height(el) - pane));
  vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(function (this: Element) { return isPane(this) ? Math.max(height(this), pane) : 0; });
  vi.spyOn(Element.prototype, "clientHeight", "get").mockImplementation(function (this: Element) { return isPane(this) ? pane : 0; });
  vi.spyOn(Element.prototype, "scrollTop", "get").mockImplementation(function (this: Element) { return isPane(this) ? clamp(this, tops.get(this) ?? 0) : 0; });
  vi.spyOn(Element.prototype, "scrollTop", "set").mockImplementation(function (this: Element, value: number) {
    if (!isPane(this) || clamp(this, value) === clamp(this, tops.get(this) ?? 0)) return;
    tops.set(this, clamp(this, value));
    setTimeout(() => this.isConnected && fireEvent.scroll(this), 1);
  });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const from = isPane(this) ? 0 : place(this);
    if (from === null) return { top: 0, bottom: 0, height: 0 } as DOMRect;
    const top = isPane(this) ? 0 : from - this.closest("[data-testid=conversation-scroll]")!.scrollTop;
    const size = isPane(this) ? pane : sizeOf(this);
    return { top, bottom: top + size, height: size } as DOMRect;
  });
  const scroll = () => screen.getByTestId("conversation-scroll");
  const name = (el: Element) => (el.matches("[data-section]") ? `== ${el.getAttribute("data-section")}` : look(el).join(" ") || "...");
  return {
    /** The lines on screen, from the top of the pane, `==` in front of a section's band. */
    shows: () => {
      const all = [...list().children].flatMap((child) => [child, ...(child.querySelector(":scope > .chat-node__body")?.children ?? child.querySelectorAll(":scope > .chat-node__loading"))]);
      return all.filter((el) => {
        const skeleton = el.matches(".chat-node__loading");
        const { top } = (skeleton ? el.parentElement! : el).getBoundingClientRect();
        const [from, size] = skeleton ? [top + 30, 600] : [top, el.matches("[data-section]") ? 30 : sizeOf(el)];
        return from < pane && from + size > 0;
      }).map(name);
    },
    /** How far the reader is from the top, and from the bottom. */
    where: () => `${scroll().scrollTop} px down, ${scroll().scrollHeight - pane - scroll().scrollTop} left`,
    /** The reader scrolls there. */
    to: async (top: number) => {
      act(() => void fireEvent.wheel(scroll()));
      act(() => void (scroll().scrollTop = top));
      await settled();
    },
    /** The reader pulls the scrollbar. */
    drag: async (top: number) => (act(() => void (scroll().scrollTop = top)), settled()),
    /** The rows, or the pane, change size once drawn. */
    resize: async (next: Record<string, number>, to = pane) => {
      Object.assign(heights, next);
      pane = to;
      await terms.resize({});
    },
  };
}
