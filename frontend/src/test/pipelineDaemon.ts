import type { Actor } from "../shared/generated/Actor";
import "./yjsClock";
import { load } from "js-yaml";
import { vi } from "vitest";
import * as Y from "yjs";
import type { LibraryEntry } from "../pipeline/model/library";
import type { EditorPipelineDef } from "../pipeline/model/pipeline";
import type { DraftParticipant } from "../shared/generated/DraftParticipant";
import type { DraftServerMessage } from "../shared/generated/DraftServerMessage";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import type { RunState } from "../shared/generated/RunState";
import { changes } from "./pipelineDoc";
import { Refusal, refuse, workspaceDaemon, type Sent } from "./workspaceDaemon";

/**
 * The daemon's pipelines in memory, over the workspace's: the registry, the Runs' own copies,
 * and the shared drafts behind a real Yjs document. A saved file is read back from its YAML,
 * so what the editor writes and what it shows again are the same thing or the scenario fails.
 */
interface Version { number: number; title: string; pipeline: EditorPipelineDef; prompts: Record<string, string>; saved_at: string; author?: Actor; external?: boolean; runs?: number }
interface Held {
  pipeline: EditorPipelineDef;
  prompts: Record<string, string>;
  diagnostics?: string[];
  versions?: Version[];
  entry?: Partial<PipelineListEntry>;
}
interface HeldRun extends Held { run: Partial<RunState> }
type Seed<T extends Held> = Record<string, EditorPipelineDef | T>;

const stem = (name: string) => name.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-");
const typeOf = (value: unknown) => (typeof value === "number" ? (Number.isInteger(value) ? "int" : "float") : typeof value === "boolean" ? "bool" : "string");

/** A pipeline's file as the daemon answers it: what the text leaves out is at its default. */
export function readFile(yaml: string): EditorPipelineDef {
  const file = load(yaml) as Record<string, unknown> & { nodes?: object[]; edges?: object[]; variables?: Record<string, unknown> };
  const variables = Object.entries(file.variables ?? {}).map(([name, v]) => [name, v !== null && typeof v === "object" ? v : { type: typeOf(v), default: v }]);
  return {
    ...file,
    variables: Object.fromEntries(variables),
    nodes: (file.nodes ?? []).map((n) => ({ inputs: [], outputs: [], interactive: false, ...n })),
    edges: file.edges ?? [],
  } as unknown as EditorPipelineDef;
}

const toY = (value: unknown): unknown => {
  if (Array.isArray(value)) return Y.Array.from(value.map(toY) as object[]);
  if (value !== null && typeof value === "object") return new Y.Map(Object.entries(value).map(([k, v]) => [k, toY(v)]));
  return value;
};

/** A socket of the page: the scenario's server is on the other end. */
export class PageSocket {
  static OPEN = 1;
  static server: (socket: PageSocket) => void;
  url: URL;
  readyState = 0;
  binaryType = "";
  heard: (data: string | Uint8Array) => void = () => {};
  gone: () => void = () => {};
  private listeners = new Map<string, ((event: object) => void)[]>();
  constructor(url: string) {
    this.url = new URL(url);
    setTimeout(() => PageSocket.server(this));
  }
  addEventListener(type: string, listener: (event: object) => void) {
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), listener]);
  }
  fire(type: string, event: object = {}) {
    this.readyState = type === "open" ? 1 : type === "close" ? 3 : this.readyState;
    for (const listener of this.listeners.get(type) ?? []) listener(event);
  }
  tell(data: object | Uint8Array) {
    if (this.readyState === 1) this.fire("message", { data: data instanceof Uint8Array ? data.slice().buffer : JSON.stringify(data) });
  }
  send(data: string | Uint8Array) {
    this.heard(typeof data === "string" ? data : new Uint8Array(data));
  }
  close() {
    this.gone();
    this.readyState = 3;
  }
}

/** The shared draft of one pipeline, on the daemon's side. */
class Draft {
  readonly doc = new Y.Doc();
  readonly sockets = new Set<PageSocket>();
  readonly presence: unknown[] = [];
  participants: Partial<DraftParticipant>[] = [];
  updates = 0;
  readonly held: () => Held;
  readonly canWrite: () => boolean;
  constructor(held: () => Held, canWrite: () => boolean) {
    this.held = held;
    this.canWrite = canWrite;
    this.doc.transact(() => {
      const { pipeline, prompts } = held();
      const nodes = pipeline.nodes.map((n) => ({ harnesses: {}, ...n }));
      for (const [k, v] of Object.entries({ ...pipeline, nodes })) if (v !== undefined) this.doc.getMap("pipeline").set(k, toY(v));
      for (const [k, v] of Object.entries(prompts)) this.doc.getMap("prompts").set(k, new Y.Text(v));
    });
    this.doc.on("update", (update: Uint8Array, from: unknown) => {
      for (const s of this.sockets) if (s !== from) s.tell(this.frame(2, update));
      this.tell({ type: "status", changes: this.changes() });
    });
  }
  private frame = (tag: number, payload: Uint8Array) => Uint8Array.from([tag, ...payload]);
  pipeline = () => this.doc.getMap("pipeline").toJSON() as EditorPipelineDef;
  prompts = () => this.doc.getMap("prompts").toJSON() as Record<string, string>;
  changes() {
    const { pipeline, prompts } = this.held();
    const lines = changes(pipeline, this.pipeline());
    const texts = Object.entries(this.prompts()).filter(([node, text]) => text !== (prompts[node] ?? "")).length;
    return Math.max(lines.filter((l) => l.startsWith("+")).length, lines.filter((l) => l.startsWith("-")).length) + texts;
  }
  tell(message: DraftServerMessage) {
    for (const s of this.sockets) s.tell(message);
  }
  accept(socket: PageSocket, connection: string) {
    socket.gone = () => this.sockets.delete(socket);
    socket.heard = (data) => {
      if (typeof data === "string") {
        const message = JSON.parse(data) as { type: string; presence?: unknown };
        if (message.type === "heartbeat") return socket.tell({ type: "heartbeat" });
        if (message.type !== "presence") throw new Error(`the draft does not know « ${message.type} »`);
        this.presence.push(message.presence);
        return;
      }
      const payload = data.slice(1);
      if (data[0] === 0) {
        socket.tell(this.frame(1, Y.encodeStateAsUpdate(this.doc, payload)));
        socket.tell(this.frame(0, Y.encodeStateVector(this.doc)));
        return;
      }
      if (data[0] === 2) this.updates++;
      Y.applyUpdate(this.doc, payload, socket);
    };
    this.sockets.add(socket);
    socket.fire("open");
    socket.tell({ type: "welcome", connection, generation: "g1", can_write: this.canWrite() });
    const me = { connection, actor: { kind: "local_operator" }, display: null, can_write: true, assistant: false, selection: null, typing: null };
    socket.tell({ type: "participants", participants: [me, ...this.participants.map((p, i) => ({ ...me, connection: `p${i}`, ...p }))] });
    socket.tell({ type: "status", changes: this.changes() });
  }
  /** Someone else changes the draft. */
  change(edit: (pipeline: Y.Map<unknown>, prompts: Y.Map<unknown>) => void) {
    this.doc.transact(() => edit(this.doc.getMap("pipeline"), this.doc.getMap("prompts")), "someone else");
  }
  /** Someone else changes one field of the node `id`. */
  node(id: string, key: string, value: unknown) {
    this.change((pipeline) => {
      const nodes = [...(pipeline.get("nodes") as Y.Array<Y.Map<unknown>>)];
      nodes.find((n) => n.get("id") === id)!.set(key, toY(value));
    });
  }
}

export function pipelineDaemon(seed: Seed<Held> = {}, runs: Seed<HeldRun> = {}, workspace: Parameters<typeof workspaceDaemon>[0] = {}) {
  const daemon = workspaceDaemon(workspace);
  const held = <T extends Held>(value: EditorPipelineDef | T): T => structuredClone("nodes" in value ? { pipeline: value, prompts: {}, run: {} } : value) as unknown as T;
  const pipelines = new Map(Object.entries(seed).map(([id, value]) => [id, held<Held>(value)]));
  const ofRun = new Map(Object.entries(runs).map(([id, value]) => [id, held<HeldRun>(value)]));
  const drafts = new Map<string, Draft>();
  const sockets = new Set<PageSocket>();
  /** The nodes kept for later, by name. */
  const library = new Map<string, LibraryEntry>();
  const options = {
    /** The daemon does not answer the page's sockets. */
    down: false,
    canWrite: true,
    /** What the daemon says of a file it reads again. */
    lint: (() => []) as (p: EditorPipelineDef) => string[],
  };
  let connections = 0;

  const versions = (p: Held): Version[] => (p.versions ??= [{ number: 1, title: "v1", pipeline: p.pipeline, prompts: p.prompts, saved_at: "2026-10-14T10:00:00Z" }]);
  const last = (p: Held) => versions(p)[0];
  const detail = (id: string, p: Held, scope: string) => ({ id, scope, path: `/pipelines/${id}.yaml`, yaml: "", pipeline: p.pipeline, prompts: p.prompts, diagnostics: p.diagnostics ?? options.lint(p.pipeline) });
  const listed = (id: string, p: Held): PipelineListEntry => ({
    id, name: p.pipeline.name, scope: "instance", path: `/pipelines/${id}.yaml`, node_count: p.pipeline.nodes.length, modified: null, variables: {},
    prompt_required: p.pipeline.prompt_required !== false, validation: { kind: "all" }, version: { number: last(p).number, title: last(p).title }, ...p.entry,
  });
  /** The file and its name go together: the id a rename gives. */
  const move = (id: string, p: Held) => {
    const to = stem(p.pipeline.name);
    if (to === id) return id;
    if (pipelines.has(to)) return refuse(`a pipeline is already named '${to}'`);
    pipelines.delete(id);
    pipelines.set(to, p);
    return to;
  };

  daemon.serve(({ method, path, body }: Sent) => {
    if (path === "/actors/me") return options.down ? new Refusal(502, null) : { kind: "local_operator" };
    const [, area, id, ...more] = path.split("/");
    const at = [method, ...more].join(" ");
    const b = (body ?? {}) as Record<string, never>;
    if (area === "runs" && ofRun.has(id)) {
      const r = ofRun.get(id)!;
      if (at === "GET") return { run_id: id, status: "running", pipeline_name: r.pipeline.name, nodes: [], ...r.run };
      if (at === "GET pipeline") return detail(id, r, "run");
      if (at === "PUT pipeline") {
        Object.assign(r, { pipeline: readFile(b.yaml), prompts: b.prompts });
        return null;
      }
      if (at === "POST commands") {
        r.run.region_max_cost_overrides = { ...r.run.region_max_cost_overrides, [b.region_id]: b.max_cost_usd };
        return null;
      }
      const source = r.run.pipeline_id ?? r.pipeline.name;
      if (at === "GET pipeline overwrite-preview") return { pipeline_id: source, pipeline_exists: pipelines.has(source), modified_since_launch: false, triggers: [] };
      if (at === "POST pipeline overwrite-default") {
        pipelines.set(source, { ...pipelines.get(source), pipeline: r.pipeline, prompts: r.prompts });
        return { pipeline_id: source };
      }
    }
    if (area === "library") {
      if (method === "GET") return [...library.values()];
      if (method === "POST" && !id) return library.set(b.name, { max_iter: null, branches: null, ...(b as object) } as LibraryEntry).get(b.name);
      const entry = library.get(id);
      if (!entry) return refuse(`no library node '${id}'`, 404);
      if (method === "DELETE") return library.delete(id) && null;
      const { prompt, ...spec } = entry;
      return { spec, prompt };
    }
    if (area !== "pipelines") return undefined;
    if (!id) {
      if (method === "GET") return [...pipelines].map(([key, p]) => listed(key, p)).sort((x, y) => x.name.localeCompare(y.name));
      const made = stem(b.name);
      if (pipelines.has(made)) return refuse(`a pipeline is already named '${made}'`);
      pipelines.set(made, { pipeline: { name: b.name, version: "1.0", variables: {}, nodes: [], edges: [] }, prompts: {} });
      return { id: made, scope: "instance", path: "" };
    }
    const p = pipelines.get(id);
    if (!p) return refuse(`no pipeline '${id}'`, 404);
    switch (more.length > 1 ? `${method} ${more[0]} n` : at) {
      case "GET":
        return detail(id, p, "instance");
      case "PUT": {
        const before = structuredClone({ pipeline: p.pipeline, prompts: p.prompts });
        const as = b.version as { new_version: boolean; title?: string; keep_old: boolean } | undefined;
        p.pipeline = readFile(b.yaml);
        const to = move(id, p);
        if (to instanceof Refusal) return Object.assign(p, before) && to;
        p.prompts = b.prompts;
        if (!b.draft) return { ok: true, id: to, renamed: to !== id };
        let kept: { id: string } | undefined;
        if (as?.keep_old) pipelines.set((kept = { id: `${to}-v${last(p).number}` }).id, { ...before, pipeline: { ...before.pipeline, name: kept.id } });
        const number = last(p).number + (as?.new_version === false ? 0 : 1);
        if (as?.new_version === false) versions(p).shift();
        versions(p).unshift({ number, title: as?.title?.trim() || `v${number}`, pipeline: p.pipeline, prompts: p.prompts, saved_at: "2026-12-23T09:00:00Z" });
        const draft = drafts.get(id);
        if (draft && to !== id) {
          drafts.delete(id);
          drafts.set(to, draft);
          draft.tell({ type: "moved", to });
        } else draft?.tell({ type: "status", changes: draft.changes() });
        return { ok: true, id: to, renamed: to !== id, version: { number, title: last(p).title }, ...(kept ? { kept } : {}) };
      }
      case "PUT rename": {
        p.pipeline = { ...p.pipeline, name: b.name };
        const to = move(id, p);
        return to instanceof Refusal ? to : { ok: true, id: to, name: b.name, renamed: to !== id };
      }
      case "PUT validation":
        p.entry = { ...p.entry, validation: body as never };
        return { ok: true, id, validation: body };
      case "POST duplicate":
        pipelines.set(`${id}-2`, { ...structuredClone(p), pipeline: { ...p.pipeline, name: `${p.pipeline.name} (2)` } });
        return { id: `${id}-2`, scope: "instance", path: "" };
      case "DELETE":
        pipelines.delete(id);
        drafts.get(id)?.tell({ type: "removed" });
        return null;
      case "GET versions":
        return { versions: versions(p).map(({ number, title, saved_at, external, runs: n }) => ({ number, title, saved_at, author: null, external: external ?? false, runs: n ?? 0 })) };
      case "GET versions n": {
        const version = versions(p).find((v) => v.number === Number(more[1]));
        return version ? { author: null, external: false, yaml: "", ...version } : refuse(`no version ${more[1]}`, 404);
      }
      default:
        return undefined;
    }
  });

  const draft = (id: string) => {
    if (!drafts.has(id)) drafts.set(id, new Draft(() => pipelines.get(id)!, () => options.canWrite));
    return drafts.get(id)!;
  };
  PageSocket.server = (socket) => {
    const [, area, id, what] = decodeURIComponent(socket.url.pathname).split("/");
    sockets.add(socket);
    if (options.down) return socket.fire("close", { code: 1006 });
    if (area !== "pipelines" || what !== "draft") return socket.fire("open");
    draft(id).accept(socket, String(++connections));
  };
  vi.stubGlobal("WebSocket", PageSocket);

  return {
    ...daemon,
    options,
    library,
    pipelines,
    runs: ofRun,
    draft,
    /** What the daemon says to every page open (`/ws`). */
    say(message: object) {
      for (const s of sockets) if (s.readyState === 1 && s.url.pathname === "/ws") s.tell(message as never);
    },
    /** The daemon goes away with every socket of the page, or comes back. */
    down(gone: boolean) {
      options.down = gone;
      if (gone) for (const s of sockets) if (s.readyState === 1) {
        s.gone();
        s.fire("close", { code: 1006 });
      }
    },
  };
}
export type PipelineDaemon = ReturnType<typeof pipelineDaemon>;
