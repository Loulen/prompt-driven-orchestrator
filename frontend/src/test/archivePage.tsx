/* eslint-disable react-refresh/only-export-components -- the helpers of a test page, never served */
/**
 * The page an archive is played on (CORE-771): the left panel over a fake
 * daemon, with what an archive brings on screen (dialog, messages), a field to
 * type in and a terminal. For the tests of each gesture that archives.
 */
import { useSyncExternalStore } from "react";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { vi } from "vitest";
import type { OperationQuestion } from "../shared/authorization/api";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { Project } from "../workspace/model/project";
import ArchiveHost from "../run/components/runsList/ArchiveHost";
import { resetArchivedSinceLoad } from "../run/store/runsList/archivedSinceLoad";
import { resetArchiving } from "../run/store/runsList/archivingRuns";
import { resetArchiveOutcome } from "../run/store/runsList/archiveOutcome";
import { announceArchivedRunsChanged } from "../run/store/runsList/useArchivedRuns";
import { useGestureRightsStore } from "../run/store/gestureRightsStore";
import { NOTHING_REFUSED } from "../run/model/runGestures";
import { resetPanelCollapse, usePanelCollapse } from "../hooks/usePanelCollapse";
import { resetOperations } from "../shared/http/operations";
import Toaster from "../shared/ui/Toaster";
import { resetToasts } from "../shared/ui/toast";
import { useSelectionStore } from "../stores/selectionStore";
import CommandField from "../app/palette/CommandField";
import UnifiedLeftPanel from "../app/UnifiedLeftPanel";

export const run = (run_id: string, over: Partial<RunListEntry> = {}) =>
  ({
    run_id, name: `Run ${run_id}`, pipeline_name: "p", status: "completed", stalled: false, started_at: null, effective_repo: "/r", ...over,
  }) as RunListEntry;

type Command = { runId: string; body: { kind: string; force?: boolean; dry_run?: boolean } };
type Answer = { status: number; body: unknown };

/** The daemon: its Runs, what it received, how it answers an archive. */
export const daemon = {
  runs: [] as RunListEntry[],
  /** Its Projects: the list is grouped by them (`project_id`). */
  projects: [] as Project[],
  sent: [] as Command[],
  answer: (() => undefined) as (c: Command) => Answer | undefined,
  /** Why the caller may not archive a Run, by its id. */
  refused: {} as Record<string, string>,
  /** Archives wait here until `release`. */
  hold: null as null | (() => void)[],
};
let listed: RunListEntry[] = [];
const listeners = new Set<() => void>();
/** Its event: the page reads the list again, without the archived Runs. */
function publish() {
  listed = daemon.runs.filter((r) => r.status !== "archived");
  listeners.forEach((l) => l());
  announceArchivedRunsChanged();
}

const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

function archiveFamily(id: string) {
  const takes = (r: RunListEntry): boolean =>
    r.run_id === id || daemon.runs.some((p) => p.run_id === r.parent_run_id && takes(p));
  daemon.runs = daemon.runs.map((r) => (takes(r) ? { ...r, status: "archived" } : r));
}

/** Its refusal: the work of `id` would be lost. */
export const LOSS = (id: string) => ({
  status: 409,
  body: {
    error: "work_not_retained",
    message: "refused",
    runs: [{ run_id: id, repos: [{ repo: "/r/shop", reason: "not_integrated", commits: [{ sha: "7c1e09a11", subject: "Apply the coupon" }], files: [] }] }],
  },
});

/** A daemon with nothing in it, a page with nothing on it; `vi.unstubAllGlobals()` ends it. */
export function startDaemon() {
  Object.assign(daemon, { runs: [], projects: [], sent: [], answer: () => undefined, refused: {}, hold: null });
  localStorage.clear();
  resetPanelCollapse();
  resetArchiving();
  resetArchivedSinceLoad();
  resetArchiveOutcome();
  resetToasts();
  resetOperations();
  useSelectionStore.getState().clear("runs");
  useGestureRightsStore.setState({ rights: NOTHING_REFUSED, viewed: null, listed: new Set() });
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      const command = /\/runs\/([^/]+)\/commands$/.exec(String(url));
      if (command && init?.method === "POST") {
        const c: Command = { runId: command[1], body: JSON.parse(String(init.body)) };
        if (c.body.dry_run) return json(200, { runs: [], retained: true });
        daemon.sent.push(c);
        const answer = daemon.answer(c);
        if (daemon.hold) await new Promise<void>((go) => daemon.hold!.push(go));
        if (answer) return json(answer.status, answer.body);
        archiveFamily(c.runId);
        return json(200, { status: "archived" });
      }
      if (String(url).endsWith("/authorize")) {
        const { operations } = JSON.parse(String(init?.body)) as { operations: OperationQuestion[] };
        return json(200, {
          decisions: operations.map(({ verb, target }) => {
            const sentence = typeof verb === "object" && verb.action === "cleanup_run" ? daemon.refused[target ?? ""] : undefined;
            return sentence ? { decision: "deny", reason: "rights", sentence } : { decision: "allow" };
          }),
        });
      }
      if (String(url).includes("archived=only")) {
        const archived = daemon.runs.filter((r) => r.status === "archived");
        const limit = Number(new URL(String(url), "http://d").searchParams.get("limit"));
        return new Response(JSON.stringify(archived.slice(0, limit)), {
          status: 200,
          headers: { "Content-Type": "application/json", "X-Total-Count": String(archived.length) },
        });
      }
      return json(200, []);
    }),
  );
}

export const closeSurfaces = vi.fn((then: () => void) => then());

export function Page({ selected }: { selected: string | null }) {
  const runs = useSyncExternalStore(
    (l) => (listeners.add(l), () => void listeners.delete(l)),
    () => listed,
  );
  const { collapsed } = usePanelCollapse("runs");
  const archived = daemon.runs.some((r) => r.run_id === selected && r.status === "archived");
  return (
    <>
      {!collapsed && (
        <UnifiedLeftPanel
          runs={runs} projects={daemon.projects} selectedRunId={selected} selectedRunArchived={archived}
          onSelectRun={() => {}} onNewRun={() => {}}
        />
      )}
      <CommandField />
      <textarea aria-label="Reply" />
      <div className="xterm"><textarea aria-label="Terminal" /></div>
      <ArchiveHost runs={runs} closeSurfaces={closeSurfaces} />
      <Toaster />
    </>
  );
}

export function openPage(runs: RunListEntry[], selected: string | null = null) {
  daemon.runs = runs;
  publish();
  return render(<Page selected={selected} />);
}

export const row = (id: string) => document.querySelector<HTMLElement>(`aside [data-run-row="${id}"]`)!;
export const archiveButton = (id: string) => within(row(id)).getByTestId("archive-run-button");
/** The archives it received: the Run, forced or not. */
export const sent = () => daemon.sent.map((c) => [c.runId, c.body.force ?? false]);
/** The daemon's event for what it did meanwhile. */
export const event = () => act(async () => publish());

export async function openMenu(id: string) {
  await userEvent.click(within(row(id)).getByTestId("run-row-menu"));
  return screen.findByTestId("run-row-menu-content");
}


/** Lets the archives held so far end (`daemon.hold`). */
export const release = () => act(async () => daemon.hold!.splice(0).forEach((go) => go()));
/** The ids of the ticked rows on screen. */
export const ticked = () =>
  [...document.querySelectorAll<HTMLElement>("aside [data-run-row][data-checked]")].map((r) => r.dataset.runRow);
export async function tick(...ids: string[]) {
  for (const id of ids) await userEvent.click(within(row(id)).getByTestId("run-select-control"));
}
