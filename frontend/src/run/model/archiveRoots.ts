/**
 * What an archive takes (CORE-771): the daemon archives a Run with its
 * finished descendants, and refuses it while one of them is live. Pure: the
 * module that sends the requests is `store/runsList/archivingRuns.ts`.
 */
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { isLiveRun } from "./runStatus";

/** One request to send: a Run, and every Run that leaves with it. */
export interface ArchiveRoot {
  id: string;
  /** Its name, else its id. */
  label: string;
  /** The Run itself, then its finished descendants, those a filter hides included. */
  family: string[];
}

/** The families of the whole list, following `parent_run_id` as the daemon does; guarded against cycles. */
function familiesOf(runs: readonly RunListEntry[]) {
  const byId = new Map(runs.map((r) => [r.run_id, r]));
  const childrenOf = new Map<string, RunListEntry[]>();
  for (const r of runs) {
    if (!r.parent_run_id) continue;
    const siblings = childrenOf.get(r.parent_run_id);
    if (siblings) siblings.push(r);
    else childrenOf.set(r.parent_run_id, [r]);
  }
  return {
    descendants(rootId: string): RunListEntry[] {
      const out: RunListEntry[] = [];
      const seen = new Set([rootId]);
      const walk = (parentId: string) => {
        for (const child of childrenOf.get(parentId) ?? []) {
          if (seen.has(child.run_id)) continue;
          seen.add(child.run_id);
          out.push(child);
          walk(child.run_id);
        }
      };
      walk(rootId);
      return out;
    },
    hasAncestorIn(run: RunListEntry, ids: ReadonlySet<string>): boolean {
      const seen = new Set([run.run_id]);
      let parent = run.parent_run_id;
      while (parent && !seen.has(parent)) {
        if (ids.has(parent)) return true;
        seen.add(parent);
        parent = byId.get(parent)?.parent_run_id;
      }
      return false;
    },
  };
}

/**
 * The requests that archive the Runs `chosen` of `runs` (the whole list, not
 * the filtered one), in the list's order: one per root. A Run whose ancestor
 * is chosen too sends none, since it leaves with that ancestor; so does one
 * that is archived already, or no longer listed.
 */
export function archiveRoots(runs: RunListEntry[], chosen: Iterable<string>): ArchiveRoot[] {
  const ids = new Set(chosen);
  const families = familiesOf(runs);
  const listed = runs.filter((r) => ids.has(r.run_id) && r.status !== "archived");
  const taken = new Set(listed.map((r) => r.run_id));
  return listed
    .filter((r) => !families.hasAncestorIn(r, taken))
    .map((r) => ({
      id: r.run_id,
      label: r.name || r.run_id,
      family: [
        r.run_id,
        ...families
          .descendants(r.run_id)
          .filter((d) => !isLiveRun(d.status) && d.status !== "archived")
          .map((d) => d.run_id),
      ],
    }));
}

/** Why a finished Run cannot be archived yet: `live` of its descendants are; `undefined` without any. */
export function liveChildrenReason(live: number): string | undefined {
  if (live === 0) return undefined;
  return `${live} child run${live === 1 ? "" : "s"} still running`;
}

/** What « Archive N » does with the ticked Runs (CORE-774). */
export interface SelectionArchive {
  /** The requests to send; none when there is nothing to take. */
  roots: ArchiveRoot[];
  /** N: every Run that leaves, children included. */
  count: number;
  /** What it takes besides the ticked Runs, and the ticked ones it leaves alone; absent when neither. */
  note?: string;
  /** Why there is nothing to take; absent when there is. */
  nothing?: string;
}

const counted = (parts: [count: number, one: string, many: string][]): string =>
  parts
    .filter(([count]) => count > 0)
    .map(([count, one, many]) => `${count} ${count === 1 ? one : many}`)
    .join(", ");

/**
 * What the archive of a selection takes of `ticked`: its finished Runs, failed
 * and halted included, each with its finished children. It leaves alone the
 * live ones, those with a live child, those already archived or on their way
 * (`waiting`), and those the caller may not archive (`whyNot`). `runs`: the
 * whole list, unfiltered.
 */
export function archiveOfSelection(
  runs: RunListEntry[],
  ticked: readonly RunListEntry[],
  {
    whyNot = () => undefined,
    waiting = new Set(),
  }: { whyNot?: (runId: string) => string | undefined; waiting?: { has(runId: string): boolean } } = {},
): SelectionArchive {
  const families = familiesOf(runs);
  const left = { live: 0, held: 0, archived: 0 };
  const refusals: string[] = [];
  const chosen: string[] = [];
  for (const run of ticked) {
    const refusal = whyNot(run.run_id);
    if (waiting.has(run.run_id)) continue;
    if (run.status === "archived") left.archived += 1;
    else if (isLiveRun(run.status)) left.live += 1;
    else if (families.descendants(run.run_id).some((d) => isLiveRun(d.status))) left.held += 1;
    else if (refusal) refusals.push(refusal);
    else chosen.push(run.run_id);
  }
  const roots = archiveRoots(runs, chosen).map((root) => ({ ...root, family: root.family.filter((id) => !waiting.has(id)) }));
  const leaving = roots.flatMap((root) => root.family);
  const live: [number, string, string][] = [
    [left.live, "live run", "live runs"],
    [left.held, "run with a live child run", "runs with a live child run"],
  ];
  if (leaving.length === 0) {
    const everyRefusal = ticked.length > 0 && ticked.every((r) => whyNot(r.run_id)) ? whyNot(ticked[0].run_id) : undefined;
    const what = counted([...live, [left.archived, "archived run", "archived runs"]]);
    return { roots: [], count: 0, nothing: refusals[0] ?? everyRefusal ?? `Nothing to archive${what ? `: ${what}` : ""}` };
  }
  const tickedIds = new Set(ticked.map((r) => r.run_id));
  const children = leaving.filter((id) => !tickedIds.has(id)).length;
  const includes = counted([[children, "child run", "child runs"]]);
  const leaves = counted(live);
  const note = [includes && `Includes ${includes}`, leaves && `Leaves ${leaves}`].filter(Boolean).join(". ");
  return { roots, count: leaving.length, note: note || undefined };
}
