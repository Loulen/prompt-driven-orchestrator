import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import { resetAppearance } from "../hooks/useAppearance";
import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import type { TriggerFire } from "../shared/generated/TriggerFire";
import type { TriggerListEntry } from "../shared/generated/TriggerListEntry";
import { resetExtensions } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import { saveFireOutcomeFilter } from "../trigger/store/fireOutcomeFilter";
import { useSelectionStore } from "../stores/selectionStore";
import type { Project } from "../workspace/model/project";
import { setClock } from "./clock";
import { type Asked, fakeDaemon, settle } from "./daemon";
import { settled } from "./hands";
import { seen } from "./seen";
import TriggersHost from "./TriggersHost";

/**
 * The Triggers list and the detail of the one chosen, over a daemon in memory that keeps the Triggers and does
 * what it is told: what the scenarios of `trigger/*.test.tsx` share. It is 1 December 2026.
 */
/** A Trigger's hours are read in UTC: it is 10:00 there. That day at `HH:MM[:SS]`, or that day of December (`0` is 30 November). */
export const on = (day: number, clock = "10:00") => new Date(Date.UTC(2026, 11, day, ...(clock.split(":").map(Number) as [number, number]))).toISOString();
export const at = (clock: string) => on(1, clock);
export { hint, key, press, settled, tab, type } from "./hands";

export const trigger = (id: string, over: Partial<TriggerListEntry> = {}): TriggerListEntry => ({
  id, name: id, pipeline_id: "ship", pipeline_name: "ship", input_template: "", variables: {}, cron: "0 9 * * *", overlap_policy: "skip", auto_name: true, enabled: true, effective_repo: "/home/me/shop", ...over,
});
export const fire = (id: number, over: Partial<TriggerFire> = {}): TriggerFire => ({ id, trigger_id: "t1", ts: "2026-12-01T03:00:00Z", outcome: "fired", ...over });

interface Seed {
  triggers?: TriggerListEntry[];
  projects?: Project[];
  fires?: TriggerFire[];
  paused?: boolean;
  /** The refused gestures, by the sentence of the refusal: `t1 update`, `t1 fire`, `pause`, `create`, `create P1`. */
  denied?: Record<string, string>;
  /** What a gesture answers instead of being done: `t1 PATCH`, `t1 DELETE`. */
  refuses?: Record<string, unknown>;
  ext?: ExtensionEntry[];
  /** The Éléments masquables this person shows or hides, by the end of their name: `next`, `overlap`. */
  elements?: Record<string, boolean>;
  /** The Pipeline of the Trigger chosen needs a prompt. */
  promptRequired?: boolean;
}

function stand(seed: Seed) {
  const state = { triggers: seed.triggers ?? [], projects: seed.projects ?? [], fires: seed.fires ?? [], paused: seed.paused ?? false, denied: seed.denied ?? {}, refuses: seed.refuses ?? {}, elements: seed.elements };
  const id = (path: string) => path.split("/")[2];
  const daemon = fakeDaemon({
    "GET /ext": seed.ext ?? [],
    "GET /projects": () => state.projects,
    "GET /projects/deleted": [],
    "GET /pipelines": [],
    "GET /sessions/support": { session: null },
    "GET /triggers": () => state.triggers,
    "GET /triggers/health": () => ({ last_tick_at: null, tick_interval_secs: 30, paused: state.paused }),
    "GET /triggers/*/fires": ({ query }: Asked) => state.fires.filter((f) => !query.outcome || query.outcome.split(",").includes(f.outcome)),
    "PATCH /triggers/*": ({ path, body }: Asked) => {
      if (state.refuses[`${id(path)} PATCH`]) return state.refuses[`${id(path)} PATCH`];
      state.triggers = state.triggers.map((t) => (t.id === id(path) ? { ...t, ...(body as object) } : t));
      return state.triggers.find((t) => t.id === id(path));
    },
    "DELETE /triggers/*": ({ path }: Asked) => {
      if (state.refuses[`${id(path)} DELETE`]) return state.refuses[`${id(path)} DELETE`];
      state.triggers = state.triggers.filter((t) => t.id !== id(path));
    },
    "POST /triggers/pause": ({ body }: Asked) => state.refuses.pause ?? { ok: true, paused: (body as { paused: boolean }).paused },
    "GET /settings": { home: "/home/me" },
    "POST /actors/display": ({ body }: Asked) => ({ displays: (body as { actors: object[] }).actors.map(() => null) }),
    "GET /actors/me/appearance": () => ({
      appearance: state.elements ? { version: 1, elements: Object.fromEntries(Object.entries(state.elements).map(([name, shown]) => [`triggers.list.${name}`, shown])) } : null,
    }),
    "PUT /actors/me/appearance": {},
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { verb: string | { action: string }; target?: string; projects?: string[] }[] }).operations.map(({ verb, target, projects }) => {
        const sentence = state.denied[[target, typeof verb === "string" ? verb : verb.action, target ? undefined : projects?.[0]].filter(Boolean).join(" ")];
        return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
      }),
    }),
  });
  return Object.assign(daemon, { state });
}

export let triggers: ReturnType<typeof stand>;
/** What was asked of the app: `run t1`, `edit t1`, `new trigger`. */
export let said: string[];
/** What the page put in the clipboard. */
export let copied: string[];
/** What « Run now » waits for. */
export let runs: { wait: Promise<unknown> | undefined };

export async function open(seed: Seed = {}) {
  cleanup();
  resetAppearance();
  if (!seed.ext) resetExtensions();
  triggers = stand(seed);
  setClock();
  vi.setSystemTime(new Date(at("10:00")));
  [said, copied, runs] = [[], [], { wait: undefined }];
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text: string) => void copied.push(text) }, configurable: true });
  render(<TriggersHost said={(line) => said.push(line)} runs={() => runs.wait} promptRequired={seed.promptRequired} />);
  await settle(400);
  await settled();
}

export function aroundEachTrigger() {
  beforeEach(() => {
    localStorage.clear();
    window.history.replaceState(null, "", "/");
  });
  afterEach(() => {
    cleanup();
    resetToasts();
    resetAppearance();
    resetExtensions();
    useSelectionStore.getState().clearAll();
    delete (navigator as { clipboard?: unknown }).clipboard;
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    saveFireOutcomeFilter([]); // kept in the page where the browser refuses it
    expect(triggers.unknown.join()).toBe("");
  });
}

export const look = (el: Element, titles = false) => seen(el, { titles });
export const part = (testId: string, titles = false) => {
  const el = screen.queryByTestId(testId);
  return el ? look(el, titles) : [`(no ${testId})`];
};
export const row = (id: string) => {
  const found = document.querySelector<HTMLElement>(`[data-trigger-row="${id}"]`);
  if (!found) throw new Error(`no row ${id}`);
  return found;
};
/** The list, one line per row or header: `* ` a Trigger selected, `> ` the one open; what the hover adds is left out. */
export function rows(titles = false) {
  const pane = document.querySelector(".lp-scroll")?.cloneNode(true) as HTMLElement | undefined;
  for (const bar of pane?.querySelectorAll("[data-testid=trigger-row-actions]") ?? []) bar.remove();
  for (const el of pane?.querySelectorAll<HTMLElement>("[data-trigger-row]") ?? []) el.prepend(`${el.dataset.checked ? "* " : ""}${el.dataset.open ? "> " : ""}`);
  return pane ? seen(pane, { titles }) : [];
}
export const inRow = async (id: string, name: string | RegExp, role = "button") => (fireEvent.click(within(row(id)).getByRole(role, { name })), settled());
/** The menu of a row, left open; then one of its lines. */
export const menu = async (id: string) => (await inRow(id, /^More actions/), seen(screen.getByRole("menu")));
export const choice = async (id: string, item: string) => (await menu(id), fireEvent.click(screen.getByRole("menuitem", { name: item })), settled());
export const choose = async (id: string) => (fireEvent.click(row(id)), await settled(), settled());
export const detail = (titles = false) => part("trigger-detail-panel", titles);
export const sent = () => triggers.asked(/^(POST|PUT|PATCH|DELETE) (?!\/(authorize|actors))/);
export const toasts = () => screen.queryAllByTestId(/^toast-(success|error|info|warning)/).map((toast) => seen(toast).join(" "));
