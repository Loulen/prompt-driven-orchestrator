import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as Y from "yjs";
import type { DraftSocketHandlers } from "../api/draftSocket";
import { SYNC_REPLY, SYNC_REQUEST, UPDATE } from "../api/draftSocket";
import type { DraftParticipant } from "../../shared/generated/DraftParticipant";
import { applyObject, applyPrompts, type Json } from "../model/draftDelta";
import { toDraftPipeline } from "../model/draftForm";
import { withRequired } from "../model/missingInput";
import type { EditorPipelineDef } from "../model/pipeline";
import { dismissDraftNotice, draftSessionOf, startDraftSessions } from "./draftSessions";
import { useEditStore } from "./editStore";
import { savePipeline } from "../api/pipelines";
import type { OpenPipeline } from "./editState";

/** The sockets the sessions opened, by pipeline id. */
const sockets = new Map<string, { handlers: DraftSocketHandlers; sent: { tag: number; payload: Uint8Array }[]; texts: unknown[] }>();

vi.mock("../api/pipelines", () => ({ savePipeline: vi.fn(), fetchPipeline: vi.fn(), fetchPipelines: vi.fn() }));

vi.mock("../api/draftSocket", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../api/draftSocket")>();
  return {
    ...actual,
    openDraftSocket: (pipelineId: string, handlers: DraftSocketHandlers) => {
      const socket = { handlers, sent: [] as { tag: number; payload: Uint8Array }[], texts: [] as unknown[] };
      sockets.set(pipelineId, socket);
      return {
        sendBinary: (tag: number, payload: Uint8Array) => {
          socket.sent.push({ tag, payload: payload.slice() });
          return true;
        },
        send: (message: unknown) => {
          socket.texts.push(message);
          return true;
        },
        close: () => sockets.delete(pipelineId),
      };
    },
  };
});

const pipeline: EditorPipelineDef = {
  name: "flow",
  version: "1.0",
  variables: {},
  nodes: [
    { id: "a", name: "A", type: "agent", inputs: [], outputs: [], view: { x: 0, y: 0 } } as never,
    { id: "b", name: "B", type: "agent", inputs: [], outputs: [], view: { x: 0, y: 100 } } as never,
  ],
  edges: [],
};

/** The daemon's side: the draft, as the server holds it. */
function serverDoc(): Y.Doc {
  const doc = new Y.Doc();
  doc.transact(() => {
    applyObject(doc.getMap("pipeline"), {}, toDraftPipeline(pipeline));
    applyPrompts(doc.getMap("prompts"), {}, { a: "Read." });
  });
  return doc;
}

function participant(connection: string): DraftParticipant {
  return {
    connection,
    actor: { kind: "local_operator" },
    display: null,
    can_write: true,
    assistant: false,
    selection: null,
    typing: null,
  };
}

function tab(): OpenPipeline {
  return { id: "flow", scope: "instance", pipeline, prompts: {}, diagnostics: [], dirty: false, externalDirty: false };
}

function join(server: Y.Doc, canWrite = true) {
  const socket = sockets.get("flow")!;
  socket.handlers.onState("ouvert");
  socket.handlers.onOpen();
  socket.handlers.onMessage({ type: "welcome", connection: "1", generation: "g1", can_write: canWrite });
  socket.handlers.onMessage({ type: "participants", participants: [participant("1"), participant("2")] });
  socket.handlers.onBinary(SYNC_REPLY, Y.encodeStateAsUpdate(server));
  socket.sent.length = 0;
  return socket;
}

function sessionOf() {
  return draftSessionOf("flow")!;
}

function current(): OpenPipeline {
  return useEditStore.getState().openTabs[0];
}

let stop: () => void;

beforeEach(() => {
  useEditStore.setState({ openTabs: [tab()], activeTabId: "flow", selection: { kind: "none", id: null }, history: {} });
  stop = startDraftSessions(useEditStore);
});

afterEach(() => {
  stop();
  useEditStore.setState({ openTabs: [], activeTabId: null });
});

describe("a pipeline tab's shared draft", () => {
  it("opens with the tab, and takes no edit before the draft arrives", () => {
    const socket = sockets.get("flow")!;
    expect(socket).toBeDefined();
    expect(current().draft?.synced).toBe(false);
    useEditStore.getState().updateNode("a", { name: "too soon" });
    expect(current().pipeline.nodes[0].name).toBe("A");
    socket.handlers.onOpen();
    expect(socket.sent[0].tag).toBe(SYNC_REQUEST);
  });

  it("shows the draft once it arrives, with its participants", () => {
    join(serverDoc());
    expect(current().draft).toMatchObject({ synced: true, canWrite: true, connection: "1", status: "live" });
    expect(current().draft?.participants).toHaveLength(2);
    expect(current().prompts).toEqual({ a: "Read." });
  });

  it("sends my change, field by field, to the daemon", () => {
    const server = serverDoc();
    const socket = join(server);
    useEditStore.getState().updateNode("a", { name: "Designer" });
    const update = socket.sent.find((m) => m.tag === UPDATE);
    expect(update).toBeDefined();
    Y.applyUpdate(server, update!.payload);
    const nodes = server.getMap("pipeline").toJSON().nodes as { name: string }[];
    expect(nodes[0].name).toBe("Designer");
  });

  it("shows a change from another participant without reloading", () => {
    const server = serverDoc();
    const socket = join(server);
    const vector = Y.encodeStateVector(server);
    const before = toDraftPipeline(pipeline);
    const after = JSON.parse(JSON.stringify(before)) as { [key: string]: Json };
    (after.nodes as { [key: string]: Json }[])[1].view = { x: 400, y: 100 };
    server.transact(() => applyObject(server.getMap("pipeline"), before, after));
    socket.handlers.onBinary(UPDATE, Y.encodeStateAsUpdate(server, vector));
    expect(current().pipeline.nodes[1].view).toEqual({ x: 400, y: 100 });
  });

  it("undoes my last change only, and names it", () => {
    const server = serverDoc();
    const socket = join(server);
    useEditStore.getState().updateNode("a", { name: "Designer" });
    expect(current().draft?.undoLabel).toBe("rename A to Designer");
    Y.applyUpdate(server, socket.sent.find((m) => m.tag === UPDATE)!.payload);
    // Someone else moves node b.
    const vector = Y.encodeStateVector(server);
    const before = server.getMap("pipeline").toJSON() as { [key: string]: Json };
    const after = JSON.parse(JSON.stringify(before)) as { [key: string]: Json };
    (after.nodes as { [key: string]: Json }[])[1].view = { x: 400, y: 100 };
    server.transact(() => applyObject(server.getMap("pipeline"), before, after));
    socket.handlers.onBinary(UPDATE, Y.encodeStateAsUpdate(server, vector));

    useEditStore.getState().undo();
    expect(current().pipeline.nodes[0].name).toBe("A");
    expect(current().pipeline.nodes[1].view).toEqual({ x: 400, y: 100 });
    expect(current().draft?.canRedo).toBe(true);
  });

  // FP of CORE-227: drawing an edge stamps its anchors right after, folded into
  // the same step. Undo removes the whole edge, and its tooltip names that.
  it("names a drawn edge after what it is, not after its stamped anchors", () => {
    join(serverDoc());
    useEditStore.getState().addEdge({ source: { node: "a", port: "out" }, target: { node: "b", port: "in" } } as never);
    useEditStore.getState().updateEdge(0, { target_side: "top", source_anchor: { side: "bottom" } } as never, { track: false });
    expect(current().draft?.undoLabel).toBe("add edge");
    useEditStore.getState().undo();
    expect(current().pipeline.edges).toHaveLength(0);
  });

  // CORE-435: a merged segment left two equal waypoints; the condition and the
  // second output set next on that edge never reached the daemon, so a reload
  // showed the edge without them.
  it("sends an edge's condition after a segment merge left two equal waypoints", () => {
    const server = serverDoc();
    const socket = join(server);
    const store = useEditStore.getState();
    store.addEdge({ source: { node: "a", port: "out" }, target: { node: "b", port: "in" } } as never);
    store.updateEdge(0, { mode: "manual", waypoints: [{ x: 0, y: 40 }, { x: 80, y: 40 }, { x: 80, y: 80 }] } as never, { track: false });
    store.updateEdge(0, { waypoints: [{ x: 0, y: 40 }, { x: 0, y: 40 }, { x: 80, y: 80 }] } as never);
    store.updateEdge(0, { waypoints: [{ x: 0, y: 40 }, { x: 40, y: 40 }, { x: 80, y: 80 }] } as never);
    store.updateEdge(0, { when: { approved: { eq: false } }, else: false } as never);
    store.updateEdge(0, { source: { node: "a", port: ["out", "notes"] } } as never);
    for (const m of socket.sent.filter((m) => m.tag === UPDATE)) Y.applyUpdate(server, m.payload);
    const edges = server.getMap("pipeline").toJSON().edges as Json[];
    expect(edges).toEqual(JSON.parse(JSON.stringify(current().pipeline.edges)));
    expect(edges[0]).toMatchObject({ when: { approved: { eq: false } }, source: { port: ["out", "notes"] } });
  });

  // CORE-758: back to the saved « Skip this node », the draft is the file again.
  it("holds what the daemon served once « If it never comes » is back to the saved choice", () => {
    const saved = { name: "spec", port_type: "markdown", frontmatter: null, required: true } as const;
    const nodes = pipeline.nodes.map((n) => (n.id === "b" ? { ...n, inputs: [saved] } : n));
    const server = new Y.Doc();
    applyObject(server.getMap("pipeline"), {}, toDraftPipeline({ ...pipeline, nodes }));
    const before = server.getMap("pipeline").toJSON();
    const socket = join(server);
    const choose = (required: boolean) => {
      const { inputs } = current().pipeline.nodes[1];
      useEditStore.getState().updateNode("b", { inputs: withRequired(inputs, "spec", required) });
    };
    choose(false);
    expect(current().draft?.undoLabel).toBe("start B without spec");
    choose(true);
    expect(current().draft?.undoLabel).toBe("skip B without spec");
    for (const m of socket.sent.filter((m) => m.tag === UPDATE)) Y.applyUpdate(server, m.payload);
    expect(server.getMap("pipeline").toJSON()).toEqual(before);
  });

  it("names the change Redo replays, as Undo does", () => {
    join(serverDoc());
    useEditStore.getState().updateNode("a", { name: "Designer" });
    expect(current().draft?.redoLabel).toBeNull();
    useEditStore.getState().undo();
    expect(current().draft?.redoLabel).toBe("rename A to Designer");
    expect(current().draft?.undoLabel).toBeNull();
    useEditStore.getState().redo();
    expect(current().draft?.redoLabel).toBeNull();
    expect(current().draft?.undoLabel).toBe("rename A to Designer");
  });

  it("reads when it may not update the pipeline: no edit, nothing sent", () => {
    const socket = join(serverDoc(), false);
    useEditStore.getState().updateNode("a", { name: "Designer" });
    expect(current().pipeline.nodes[0].name).toBe("A");
    expect(socket.sent.filter((m) => m.tag === UPDATE)).toHaveLength(0);
  });

  it("marks the tab unsaved from the draft's changes, whoever made them", () => {
    const socket = join(serverDoc());
    socket.handlers.onMessage({ type: "status", changes: 3 });
    expect(current().dirty).toBe(true);
    socket.handlers.onMessage({ type: "status", changes: 0 });
    expect(current().dirty).toBe(false);
  });

  it("tells the others what I selected", () => {
    const socket = join(serverDoc());
    useEditStore.getState().setSelection({ kind: "node", id: "b" });
    expect(socket.texts.at(-1)).toEqual({
      type: "presence",
      presence: { selection: { kind: "node", id: "b" }, typing: null },
    });
  });

  it("stops, and reads, once the pipeline is deleted", () => {
    const socket = join(serverDoc());
    socket.handlers.onMessage({ type: "removed" });
    expect(sockets.has("flow")).toBe(false);
    expect(current().draft).toMatchObject({ status: "offline", canWrite: false });
  });

  it("edits without a draft when the draft cannot open", () => {
    const socket = sockets.get("flow")!;
    socket.handlers.onMessage({ type: "unavailable", message: "the file no longer reads" });
    expect(current().draft).toBeUndefined();
    expect(sockets.has("flow")).toBe(false);
    useEditStore.getState().updateNode("a", { name: "Designer" });
    expect(current().pipeline.nodes[0].name).toBe("Designer");
  });

  it("opens a prompt for typing without showing an empty one", () => {
    const server = serverDoc();
    const socket = join(server);
    useEditStore.getState().setSelection({ kind: "node", id: "b" });
    sessionOf().openPrompt("b");
    const opened = socket.sent.find((m) => m.tag === UPDATE);
    expect(opened).toBeDefined();
    Y.applyUpdate(server, opened!.payload);
    expect(server.getMap("prompts").get("b")).toBeInstanceOf(Y.Text);
    // A change from elsewhere reads the draft back: still no prompt for b.
    socket.handlers.onBinary(UPDATE, Y.encodeStateAsUpdate(server));
    expect(current().prompts).toEqual({ a: "Read." });
  });

  it("saves with the draft as the tab holds it", async () => {
    join(serverDoc());
    const content = sessionOf().content();
    expect(content.prompts).toEqual({ a: "Read." });
    expect((content.pipeline as { name: string }).name).toBe("flow");
    vi.mocked(savePipeline).mockResolvedValueOnce({ ok: true });
    await useEditStore.getState().save("flow");
    expect(savePipeline).toHaveBeenCalledWith("flow", expect.any(String), { a: "Read." }, "instance", content, undefined);
    // ADR-0088: as the « Save… » window says.
    const replace = { new_version: false, keep_old: true };
    vi.mocked(savePipeline).mockResolvedValueOnce({ ok: true, version: { number: 1, title: "v1" } });
    await useEditStore.getState().save("flow", replace);
    expect(vi.mocked(savePipeline).mock.calls.at(-1)?.[5]).toEqual(replace);
  });

  it("follows a rename to the new id", () => {
    const socket = join(serverDoc());
    socket.handlers.onMessage({ type: "moved", to: "shipping" });
    expect(current().id).toBe("shipping");
    expect(sockets.has("shipping")).toBe(true);
  });
});

describe("the notices of a shared draft", () => {
  it("are kept on the tab until dismissed, the newest three", () => {
    const socket = join(serverDoc());
    const notice = (n: number) => ({
      kind: "external_edit" as const,
      file: "flow.yaml",
      version: { number: n, title: "external edit" },
      fields: ["name of a"],
    });
    for (const n of [2, 3, 4, 5]) socket.handlers.onMessage({ type: "notice", notice: notice(n) });
    const kept = current().draft!.notices;
    expect(kept.map((entry) => (entry.notice.kind === "external_edit" ? entry.notice.version.number : 0))).toEqual([3, 4, 5]);

    dismissDraftNotice("flow", kept[0].id);
    expect(current().draft!.notices).toHaveLength(2);
  });

  it("give way once the tab saves the draft they changed as a version", async () => {
    const socket = join(serverDoc());
    socket.handlers.onMessage({
      type: "notice",
      notice: { kind: "external_edit", file: "flow.yaml", version: { number: 2, title: "external edit" }, fields: [] },
    });
    expect(current().draft!.notices).toHaveLength(1);
    // A notice heard while the save is on its way is not in the saved version.
    vi.mocked(savePipeline).mockImplementationOnce(async () => {
      socket.handlers.onMessage({
        type: "notice",
        notice: { kind: "external_edit", file: "flow.yaml", version: { number: 3, title: "external edit" }, fields: [] },
      });
      return { ok: true, version: { number: 4, title: "v4" } };
    });
    await useEditStore.getState().save("flow", { new_version: true, keep_old: false });
    const left = current().draft!.notices;
    expect(left.map((entry) => (entry.notice.kind === "external_edit" ? entry.notice.version.number : 0))).toEqual([3]);
  });

  it("stay when the save fails", async () => {
    const socket = join(serverDoc());
    socket.handlers.onMessage({
      type: "notice",
      notice: { kind: "external_edit", file: "flow.yaml", version: { number: 2, title: "external edit" }, fields: [] },
    });
    vi.mocked(savePipeline).mockRejectedValueOnce(new Error("disk full"));
    await useEditStore.getState().save("flow", { new_version: true, keep_old: false });
    expect(current().draft!.notices).toHaveLength(1);
  });
});
