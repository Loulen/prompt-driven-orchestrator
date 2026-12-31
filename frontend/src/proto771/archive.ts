/** PROTOTYPE CORE-771 (throwaway): the one archive path (row, selection, Project). */
import { create } from "zustand";
import { request } from "../shared/http/client";
import { beginOperation } from "../shared/http/operations";
import { showToast, useToasts } from "../shared/ui/toast";
import { isLiveRun } from "../run/model/runStatus";
import { workNotRetainedOf } from "../run/model/retainedWork";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { BulkItemResult } from "../lib/bulk";
import type { RunTreeNode } from "../run/model/runTree";
import { useArchivingStore } from "../run/store/runsList/archivingRuns";
import { useSelectionStore } from "../stores/selectionStore";
import { fake } from "./fakeDaemon";

export interface Batch { id: number; origin: string; total: number; done: number }
export const useArchive = create<{ batches: Batch[]; review: BulkItemResult[] | null; show: number }>(() => ({
  batches: [], review: null, show: 0,
}));
export const useBatch = (origin: string) => useArchive((s) => s.batches.find((b) => b.origin === origin));

const s = (n: number) => (n === 1 ? "" : "s");

function descendants(all: RunListEntry[], id: string): RunListEntry[] {
  const kids = all.filter((r) => r.parent_run_id === id);
  return kids.flatMap((k) => [k, ...descendants(all, k.run_id)]);
}
export function liveChildren(all: RunListEntry[], id: string): number {
  return descendants(all, id).filter((r) => isLiveRun(r.status)).length;
}
export const liveChildReason = (n: number) => `${n} child run${s(n)} still running`;
/** The Run and what leaves with it. */
export function family(all: RunListEntry[], id: string): string[] {
  return [id, ...descendants(all, id).filter((r) => r.status !== "archived" && !isLiveRun(r.status)).map((r) => r.run_id)];
}
export interface ArchiveSet { roots: RunListEntry[]; total: number; live: number; liveParents: number; failedChildren: number; children: number }

export function selectionSet(all: RunListEntry[], ticked: RunListEntry[]): ArchiveSet {
  const busy = useArchivingStore.getState().ids;
  const active = ticked.filter((r) => r.status !== "archived" && !busy.has(r.run_id));
  const live = active.filter((r) => isLiveRun(r.status)).length;
  const finished = active.filter((r) => !isLiveRun(r.status));
  const ok = finished.filter((r) => liveChildren(all, r.run_id) === 0);
  const ids = new Set(ok.map((r) => r.run_id));
  const inSet = (r: RunListEntry): boolean => {
    const p = all.find((x) => x.run_id === r.parent_run_id);
    return p ? ids.has(p.run_id) || inSet(p) : false;
  };
  const roots = ok.filter((r) => !inSet(r));
  const total = new Set(roots.flatMap((r) => family(all, r.run_id))).size;
  return { roots, total, live, liveParents: finished.length - ok.length, failedChildren: 0, children: total - ok.length };
}

export function projectSet(all: RunListEntry[], nodes: RunTreeNode[], matches: (r: RunListEntry) => boolean): ArchiveSet {
  const busy = useArchivingStore.getState().ids;
  const roots: RunListEntry[] = [];
  const walk = (n: RunTreeNode) => {
    if (isLiveRun(n.run.status) || busy.has(n.run.run_id)) return;
    if (n.run.status === "completed" && matches(n.run) && liveChildren(all, n.run.run_id) === 0) {
      roots.push(n.run);
      return;
    }
    n.children.forEach(walk);
  };
  nodes.forEach(walk);
  const ids = roots.flatMap((r) => family(all, r.run_id));
  const rootIds = new Set(roots.map((r) => r.run_id));
  const failedChildren = ids.filter((id) => !rootIds.has(id) && all.find((r) => r.run_id === id)?.status === "failed").length;
  return { roots, total: ids.length, live: 0, liveParents: 0, failedChildren, children: ids.length - roots.length };
}

function mark(ids: string[], on: boolean) {
  useArchivingStore.setState((st) => {
    const next = new Set(st.ids);
    ids.forEach((id) => (on ? next.add(id) : next.delete(id)));
    return { ids: next };
  });
}

/** The person types, or a dialog is already open: nothing opens by itself. */
function busyPerson(): boolean {
  const a = document.activeElement;
  return Boolean(a?.closest('input:not([type=checkbox]),textarea,[contenteditable="true"],.xterm') || document.querySelector('[role="dialog"]'));
}

/** The last success still on screen: the next one adds to it. */
let last: { toast: number; count: number } | null = null;
function sayArchived(count: number) {
  const still = last && useToasts.getState().toasts.some((t) => t.id === last!.toast) ? last : null;
  if (still) useToasts.getState().dismiss(still.toast);
  const sum = count + (still?.count ?? 0);
  const id = showToast({
    kind: "success",
    message: `${sum} run${s(sum)} archived`,
    action: { label: "Show", run: () => useArchive.setState((st) => ({ show: st.show + 1 })) },
  });
  last = { toast: id, count: sum };
}

/** The keyboard keeps its place: the row after the one that left, else the list. */
function keepPlace() {
  const list = document.querySelector<HTMLElement>(".lp-scroll");
  const at = document.activeElement;
  if (!list || !at || !list.contains(at)) return () => {};
  const keyboard = at.matches(":focus-visible");
  const rows = [...list.querySelectorAll<HTMLElement>("[data-run-row]")].map((r) => r.dataset.runRow!);
  const i = rows.indexOf(at.closest<HTMLElement>("[data-run-row]")?.dataset.runRow ?? "");
  return () => {
    setTimeout(() => {
      if (document.activeElement !== document.body) return;
      const find = (id: string) => list.querySelector<HTMLElement>(`[data-run-row="${id}"]:not([data-archived])`);
      const next = i < 0 ? null : [...rows.slice(i + 1), ...rows.slice(0, i).reverse()].map(find).find(Boolean);
      (keyboard && next ? next : list).focus({ preventScroll: true });
    }, 60);
  };
}

let nextBatch = 1;
export async function archive(all: RunListEntry[], roots: { run_id: string; name?: string }[], origin: string, force = false) {
  if (roots.length === 0 || useArchive.getState().batches.some((b) => b.origin === origin)) return;
  const id = nextBatch++;
  const families = new Map(roots.map((r) => [r.run_id, family(all, r.run_id)]));
  const total = [...families.values()].reduce((n, f) => n + f.length, 0);
  const place = keepPlace();
  mark([...families.values()].flat(), true);
  // The batch takes its Runs out of the selection: the ones left alone stay ticked.
  const ticked = new Set(useSelectionStore.getState().runs);
  useSelectionStore.getState().deselect("runs", [...families.values()].flat());
  useArchive.setState((st) => ({ batches: [...st.batches, { id, origin, total, done: 0 }] }));
  const end = beginOperation(total === 1 ? "Archiving run" : `Archiving ${total} runs`);
  fake.hint = roots.length;
  let archived = 0;
  const refused: BulkItemResult[] = [];
  const failed: BulkItemResult[] = [];
  for (const r of roots) {
    const label = r.name ?? r.run_id;
    try {
      await request("POST", `/runs/${r.run_id}/commands`, {
        body: force ? { kind: "cleanup_run", force: true } : { kind: "cleanup_run" }, responseMode: "void", silent: true,
      });
      archived += families.get(r.run_id)!.length;
      useArchive.setState((st) => ({
        batches: st.batches.map((b) => (b.id === id ? { ...b, done: archived } : b)),
      }));
    } catch (e) {
      mark(families.get(r.run_id)!, false);
      (workNotRetainedOf(e) ? refused : failed).push({
        id: r.run_id, label, ok: false, error: e instanceof Error ? e.message : String(e), cause: e,
      });
    }
  }
  end(undefined, true);
  useArchive.setState((st) => ({ batches: st.batches.filter((b) => b.id !== id) }));
  // What did not leave comes back ticked, as it was.
  const back = [...refused, ...failed].map((r) => r.id).filter((x) => ticked.has(x));
  if (back.length) useSelectionStore.getState().selectVisible("runs", back);
  place();

  const parts = [
    ...(archived > 0 ? [`${archived} run${s(archived)} archived`] : []),
    ...(failed.length > 0 ? [`${failed.length} failed`] : []),
  ];
  const review = refused.length > 0 && busyPerson();
  if (review) {
    const lost = `${refused.length}${archived > 0 || failed.length > 0 ? "" : ` run${s(refused.length)}`} would lose work`;
    showToast({
      kind: "warning", sticky: true, message: [...parts, lost].join(", "),
      action: { label: "Review", run: () => useArchive.setState({ review: refused }) },
    });
  } else if (failed.length > 0) {
    showToast({ kind: "error", message: `${parts.join(", ")}: ${failed[0].error}` });
  } else if (archived > 0) sayArchived(archived);
  if (refused.length > 0 && !review) useArchive.setState({ review: refused });
}
