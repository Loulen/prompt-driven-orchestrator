import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import { resetAppearance } from "../hooks/useAppearance";
import { useEditStore } from "../pipeline/store/editStore";
import { useGestureRightsStore } from "../run/store/gestureRightsStore";
import { resetRunCosts } from "../run/store/runCosts";
import { useRunCreationRightsStore } from "../run/store/runCreationRightsStore";
import { resetArchivedSinceLoad } from "../run/store/runsList/archivedSinceLoad";
import { resetArchiving } from "../run/store/runsList/archivingRuns";
import { resetRetrying } from "../run/store/runsList/retryingTeardowns";
import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import type { DeletedProject } from "../shared/generated/DeletedProject";
import type { Presence } from "../shared/generated/Presence";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import { useSelectionStore } from "../stores/selectionStore";
import type { Project } from "../workspace/model/project";
import { setClock } from "./clock";
import { type Asked, fakeDaemon, settle, Socket, Status } from "./daemon";
import { settled } from "./hands";
import { run, SHOP } from "./runEntry";
import RunsListHost from "./RunsListHost";
import { seen } from "./seen";

export { at, on } from "./clock";
export { hint, key, press, settled, tab, type } from "./hands";

/**
 * The Runs list on screen, as the app shows it: the left panel, its real stores and windows, its lists over a
 * daemon in memory that keeps the Runs and does what it is told. What the scenarios of `run/runsList*.test.tsx`
 * share. It is 10:00 on 1 December 2026.
 */
const LIVE = ["running", "awaiting_user", "paused", "waiting_for_runner", "preparing"];

interface Seed {
  /** Every Run of the instance, the archived ones included, in the order of the lists. */
  runs?: RunListEntry[];
  projects?: Project[];
  deleted?: DeletedProject[];
  triggers?: { id: string; name: string }[];
  pipelines?: string[];
  /** The cost of a Run, in dollars, or the whole answer; a Run left out has none. */
  costs?: Record<string, number | object>;
  presences?: Record<string, Presence[]>;
  /** The refused gestures, by the sentence of the refusal: `r1 pause_run`, `r1 delete`, `create P1`, `create`. */
  denied?: Record<string, string>;
  /** What a command answers instead of being done: `r1 pause_run`. A forced archive passes over a work not retained. */
  refuses?: Record<string, Status>;
  /** What the check of an archive finds. */
  checks?: Record<string, unknown>;
  ext?: ExtensionEntry[];
  /** The Éléments masquables this person shows or hides, by the end of their name: `cost`, `parent`. */
  elements?: Record<string, boolean>;
  /** The Run of the address. */
  open?: string;
}

function stand(seed: Seed) {
  const state = {
    runs: seed.runs ?? [], projects: seed.projects ?? [], deleted: seed.deleted ?? [], triggers: (seed.triggers ?? []).map((t) => ({ pipeline_id: "ship", pipeline_name: "ship", cron: "0 9 * * *", enabled: true, effective_repo: SHOP, ...t })),
    pipelines: (seed.pipelines ?? []).map((name) => ({ id: name, name })), costs: seed.costs ?? {}, presences: seed.presences ?? {},
    denied: seed.denied ?? {}, refuses: seed.refuses ?? {}, checks: seed.checks ?? {}, elements: seed.elements,
    /** What a command waits for before it is done. */
    hold: undefined as Promise<unknown> | undefined,
  };
  const archived = (r: RunListEntry) => r.status === "archived";
  const find = (id: string) => state.runs.find((r) => r.run_id === id);
  const tell = (kind: string, run_id: string) =>
    setTimeout(() => daemon.sockets.forEach((s) => s.path.startsWith("/ws") && s.readyState === Socket.OPEN && s.say({ type: "event", event: { run_id, kind, payload: {} } })));
  const change = (id: string, over: Partial<RunListEntry>, kind: string) => {
    state.runs = state.runs.map((r) => (r.run_id === id ? { ...r, ...over } : r));
    tell(kind, id);
  };
  /** An archive takes the children that are over with it. */
  const archive = (id: string) => {
    const from = find(id)!.status;
    change(id, { status: "archived", archived_from: from, archived_at: new Date().toISOString() }, "run_archived");
    for (const child of state.runs) if (child.parent_run_id === id && !archived(child) && !LIVE.includes(child.status)) archive(child.run_id);
  };
  const daemon = fakeDaemon({
    "GET /ext": seed.ext ?? [],
    "GET /projects": () => state.projects,
    "GET /projects/deleted": () => state.deleted,
    "GET /triggers": () => state.triggers,
    "GET /pipelines": () => state.pipelines,
    "GET /sessions/support": { session: null },
    "GET /actors/me/appearance": () => ({
      appearance: state.elements ? { version: 1, elements: Object.fromEntries(Object.entries(state.elements).map(([name, shown]) => [`runs.list.${name}`, shown])) } : null,
    }),
    "PUT /actors/me/appearance": {},
    "POST /authorize": ({ body }: Asked) => state.refuses.authorize ?? ({
      decisions: (body as { operations: { resource: string; verb: string | { action: string }; target?: string; projects?: string[] }[] }).operations.map(({ verb, target, projects }) => {
        const sentence = state.denied[[target, typeof verb === "string" ? verb : verb.action, projects?.[0]].filter(Boolean).join(" ")];
        return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
      }),
    }),
    "GET /runs": ({ query }: Asked) => {
      if (query.archived !== "only") {
        // An archived parent is left out of the list, and named on its children.
        return state.runs.filter((r) => !archived(r)).map((r) => {
          const parent = r.parent_run_id ? find(r.parent_run_id) : undefined;
          return parent && archived(parent) ? { ...r, parent_name: parent.name, parent_status: "archived" } : r;
        });
      }
      if (state.refuses.archived) return state.refuses.archived;
      // Of the filters, it applies the Pipeline and the search alone: the scenarios read the others in the question.
      const all = state.runs.filter((r) => archived(r) && (!query.pipeline || query.pipeline.split(",").includes(r.pipeline_name)) && (!query.q || r.name!.includes(query.q)));
      const [offset, limit] = [Number(query.offset), Number(query.limit)];
      return new Response(JSON.stringify(all.slice(offset, offset + limit)), {
        headers: { "Content-Type": "application/json", "X-Total-Count": `${all.length}`, "X-Archive-Incomplete-Count": `${all.filter((r) => r.archive_incomplete).length}` },
      });
    },
    "GET /runs/*": ({ path }: Asked) => ({ nodes: {}, ...find(path.split("/")[2]) }),
    "GET /runs/costs": ({ query }: Asked) => state.refuses.costs ?? ({
      runs: query.ids.split(",").filter((id) => state.costs[id] !== undefined).map((run_id) => {
        const cost = state.costs[run_id];
        return { run_id, cost: typeof cost === "number" ? { usd: cost, partial: false, unpriced_models: [], uncosted_harnesses: [], by_harness: [] } : cost };
      }),
    }),
    "GET /runs/presences": () => ({ runs: Object.entries(state.presences).map(([run_id, presences]) => ({ run_id, presences })) }),
    "POST /sessions/*/shell": ({ path }: Asked) => state.refuses[`${path.split("/")[2]} shell`] ?? { session: `shell-${path.split("/")[2]}`, created: true },
    "DELETE /runs/*": async ({ path }: Asked) => {
      const id = path.split("/")[2];
      await state.hold;
      if (state.refuses[`${id} delete`]) return state.refuses[`${id} delete`];
      state.runs = state.runs.filter((r) => r.run_id !== id);
    },
    "POST /runs/*/commands": async ({ path, body }: Asked) => {
      const id = path.split("/")[2];
      const { kind, dry_run, force, name } = body as { kind: string; dry_run?: boolean; force?: boolean; name?: string };
      if (dry_run) return state.checks[id] ?? { retained: true, runs: [] };
      await state.hold;
      const no = state.refuses[`${id} ${kind}`];
      if (no && !(force && no.status === 409)) return no;
      if (kind === "pause_run") change(id, { status: "paused" }, "run_paused");
      if (kind === "resume_run") change(id, { status: "running" }, "run_resumed");
      if (kind === "rename_run") change(id, { name: name || undefined }, "run_renamed");
      if (kind === "cleanup_run") archive(id);
      // The daemon answers at once: `change` says later how it ended.
      if (kind === "retry_teardown") return undefined;
      if (kind === "retry_all") {
        archive(id);
        state.runs = [run(`${id}-again`), ...state.runs];
        return { run_id: `${id}-again` };
      }
    },
  });
  return Object.assign(daemon, { state, change });
}

export let list: ReturnType<typeof stand>;
/** What the list asked of the app: `open r1`, `new run`, `trigger t1`. */
export let said: string[];
/** The rows the page scrolled to, in turn. */
export let scrolled: string[];
/** What the page put in the clipboard. */
export let copied: string[];
/** A Run is chosen elsewhere than in the list. */
export let choose: (runId: string | null) => Promise<void>;

/** What a page forgets as it leaves. */
function forget() {
  cleanup();
  for (const reset of [resetToasts, resetAppearance, resetRunCosts, resetArchiving, resetRetrying, resetArchivedSinceLoad]) reset();
  useSelectionStore.getState().clearAll();
  for (const store of [useGestureRightsStore, useRunCreationRightsStore, useEditStore]) store.setState(store.getInitialState() as never, true);
}

/** The Runs list on screen, the daemon knowing `seed`; again, with the same browser: a reload. */
export async function open(seed: Seed = {}) {
  forget();
  list = stand(seed);
  setClock();
  [said, scrolled, copied] = [[], [], []];
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text: string) => void copied.push(text) }, configurable: true });
  Element.prototype.scrollIntoView = function (this: HTMLElement) {
    if (this.dataset.runRow) scrolled.push(this.dataset.runRow);
  };
  render(<RunsListHost first={seed.open ?? null} said={(line) => said.push(line)} give={(select) => (choose = async (runId) => { select(runId); await settled(); })} />);
  await settle(400); // the lists read again once the stream opens
  await settled();
}

export function aroundEachList() {
  beforeEach(() => {
    localStorage.clear();
    history.replaceState(null, "", "/");
  });
  afterEach(() => {
    forget();
    delete (navigator as { clipboard?: unknown }).clipboard;
    resetExtensions();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    expect(list.unknown.join()).toBe("");
  });
}

/**
 * The list, one line per row or header: `· ` for each level of depth, `* ` a Run selected, `> ` the Run open, its
 * second line after ` | `; what the hover adds is left out.
 */
export function rows() {
  const copy = document.querySelector(".lp-scroll")!.cloneNode(true) as HTMLElement;
  for (const hover of copy.querySelectorAll(".lp-hover, .lp-hover-in")) hover.remove();
  for (const row of copy.querySelectorAll<HTMLElement>("[data-run-row]")) {
    row.prepend("· ".repeat(Number(row.dataset.depth)) + (row.dataset.checked ? "* " : "") + (row.dataset.open ? "> " : ""));
    row.querySelector(".lp-l2")?.prepend("| ");
    for (const pips of row.querySelectorAll(".lp-pips i")) pips.append(`${(pips as HTMLElement).dataset.st}`);
  }
  return seen(copy, { sr: false });
}
/** The names alone, in the order of the list. */
export const names = () => [...document.querySelectorAll('[data-testid="run-display-label"]')].map((el) => el.textContent);
export const row = (id: string) => {
  const found = document.querySelector<HTMLElement>(`[data-run-row="${id}"]`);
  if (!found) throw new Error(`no row ${id}: ${names().join(", ")}`);
  return found;
};
/** What the hover adds to a row. */
export const hover = (id: string) => seen(row(id).querySelector(".lp-hover")!).join();
export const header = () => seen(document.querySelector(".sh-left-head__acts")!).join();
export const part = (testId: string, titles = false) => {
  const el = screen.queryByTestId(testId);
  return el ? seen(el, { titles }) : [`(no ${testId})`];
};
/** The window open, the toasts. */
export const dialog = () => seen(screen.getByRole("dialog"));
/** Click the button `name` of the window open. */
export const answer = async (name: string) => (fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name })), settled());
export const toasts = () => screen.queryAllByTestId(/^toast-(success|error|info)/).map((toast) => seen(toast).join(" "));

/** Click what a row holds: its status, `name`, or the button `name`. */
export const inRow = async (id: string, name: string | RegExp) => (fireEvent.click(within(row(id)).getByRole("button", { name })), settled());
export const check = async (id: string, init: MouseEventInit = {}) => (fireEvent.click(within(row(id)).getByRole("checkbox"), init), settled());
/** The menu of a row: its lines. It stays open. */
export async function menu(id: string) {
  await inRow(id, /^More actions/);
  return seen(screen.getByRole("menu"));
}
/** Choose `item` in the menu of a row. */
export async function choice(id: string, item: string) {
  await menu(id);
  fireEvent.click(screen.getByRole("menuitem", { name: item }));
  await settled();
}
/** What the page asked the daemon to do, but the rights. */
export const sent = () => list.asked(/^(POST|PUT|DELETE) (?!\/(authorize|actors))/).map((line) => line.replace("/commands", ""));

/** One extension, « Demo », and its contributions: `[location, id, component or command]`. */
export function serve(contributions: [string, string, string, string][], components: object) {
  resetExtensions();
  setBundleLoader(async () => components as never);
  return [{
    id: "demo", name: "Demo", version: "1.0.0",
    ui: {
      bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, locations: [],
      commands: contributions.filter(([, type]) => type === "action").map(([, , id, title]) => ({ id, title, export: id })),
      contributions: contributions.map(([location, type, id, component]) => ({ location, type, id, label: component, ...(type === "action" ? { command: id } : { component }) })),
    },
  }] as unknown as ExtensionEntry[];
}
