/**
 * Where the Mode Chat's thread poses a live artifact (CORE-483, ADR draft « Les
 * composants injectés sont décrits en OpenUI Lang », « L'Artefact live devient
 * la seule écriture »): under the row of actions holding the Transcript's
 * first write of its file. A rewrite updates it in place (CORE-490) and the
 * thread counts the writes (« 2nd write »). Pure: no store, no request.
 */

import type { LiveArtifactIO } from "../../shared/generated/LiveArtifactIO";
import type { ThreadItem, ToolEntry } from "./conversation";
import { producedFiles } from "./chatWork";

/** The tool calls that write a file, their detail the file's path (lower case: harnesses differ in case). */
const WRITE_TOOLS = new Set(["write", "edit", "multiedit"]);

/**
 * One live artifact anchored at its first write, and how many writes of its
 * file the rows read so far hold (1: the first). Limit: on a long Run read from
 * its newest end, the writes in pages not loaded yet are not counted, and it
 * sits at the earliest write read until the older pages load.
 */
export interface LiveAnchor<A> {
  artifact: A;
  writes: number;
}

/** The live artifacts of the thread, anchored or left for its foot. */
export interface LivePlacement<A> {
  /** By the key of the row they follow, in the order of the artifacts. */
  anchored: Map<string, LiveAnchor<A>[]>;
  /**
   * The ones no write of the rows read names, posed at the thread's foot so
   * they stay in sight: written by another tool (a `Bash` redirection, a
   * harness naming its calls otherwise), or in a page not loaded yet — they
   * move up to their write once it is read.
   */
  tail: A[];
}

/**
 * Whether a write's detail names the file at `path` (relative to the artifacts
 * folder, `planner/iter-1/live/results.md`): the harness gives the path it was
 * called with, absolute or relative to the worktree.
 */
export function writesFile(summary: string, path: string): boolean {
  const detail = summary.trim().replace(/\\/g, "/").replace(/\/+$/, "");
  const file = path.replace(/^\/+/, "");
  if (!detail || !file) return false;
  return detail === file || detail.endsWith(`/${file}`);
}

function isWrite(tool: ToolEntry): boolean {
  return WRITE_TOOLS.has(tool.name.toLowerCase()) && tool.status !== "error";
}

/**
 * Each live artifact under the row of actions that first wrote one of its files
 * (rows in transcript order); an artifact no write of the rows names goes to the foot.
 */
export function placeLiveArtifacts<A extends Pick<LiveArtifactIO, "files">>(
  items: readonly ThreadItem[],
  artifacts: readonly A[],
): LivePlacement<A> {
  const writes = items.flatMap((item) =>
    item.kind === "activity" ? item.tools.filter(isWrite).map((tool) => ({ key: item.key, summary: tool.summary })) : [],
  );
  const anchored = new Map<string, LiveAnchor<A>[]>();
  const tail: A[] = [];
  for (const artifact of artifacts) {
    const paths = producedFiles(artifact).map((f) => f.path);
    const own = writes.filter((w) => paths.some((p) => writesFile(w.summary, p)));
    const first = own[0];
    if (!first) {
      tail.push(artifact);
      continue;
    }
    const at = anchored.get(first.key) ?? [];
    at.push({ artifact, writes: own.length });
    anchored.set(first.key, at);
  }
  return { anchored, tail };
}

/** « 2nd write », « 3rd write », « 11th write »; `null` for the first. */
export function writeOrdinal(writes: number): string | null {
  if (writes < 2) return null;
  const tens = writes % 100;
  const suffix = tens >= 11 && tens <= 13 ? "th" : ({ 1: "st", 2: "nd", 3: "rd" } as Record<number, string>)[writes % 10] ?? "th";
  return `${writes}${suffix} write`;
}
