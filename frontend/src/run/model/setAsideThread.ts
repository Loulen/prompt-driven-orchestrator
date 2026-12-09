/**
 * A set-aside node's Conversation (ADR-0133): PDO's lines about where its Run
 * stands, and the answer it keeps, among the rows the Transcript gives. Pure.
 */

import type { LastResume } from "../../shared/generated/LastResume";
import type { SetAside } from "../../shared/generated/SetAside";
import { ANSWER_KEY, type ThreadItem } from "./conversation";
import { resumedLine, setAsideThread } from "./setAside";

export interface SetAsideThreadContext {
  nodeId: string;
  /** The iteration on screen, and the node's current one. */
  iter: number;
  nodeIter: number;
  /** The node is set aside. */
  nodeSetAside: boolean;
  setAside: SetAside | null | undefined;
  lastResume: LastResume | null | undefined;
}

/**
 * The thread's rows with PDO's set-aside lines: while the node is set aside,
 * after the Transcript, « set aside at … », the answer kept, where its
 * Reprise stands; once resumed, « resumed on … » after the message the
 * resumed session read first (its answer, else PDO's last line).
 */
export function withSetAsideRows(items: ThreadItem[], ctx: SetAsideThreadContext): ThreadItem[] {
  if (ctx.iter !== ctx.nodeIter) return items;
  const index = items[items.length - 1]?.index ?? 0;
  if (ctx.nodeSetAside && ctx.setAside) {
    const thread = setAsideThread(ctx.setAside, ctx.nodeId, ctx.iter);
    const rows: ThreadItem[] = [{ kind: "runtime", key: "set-aside", index, text: thread.setAside }];
    if (thread.answer) rows.push({ kind: "message", key: "set-aside-answer", index, from: "human", text: thread.answer });
    if (thread.phase) rows.push({ kind: "runtime", key: "set-aside-phase", index, text: thread.phase });
    return [...items, ...rows];
  }
  const resumed = resumedLine(ctx.lastResume, ctx.nodeId);
  if (!resumed) return items;
  const row: ThreadItem = { kind: "runtime", key: "resumed", index, text: resumed };
  const answered = items.findLastIndex((item) => item.key.endsWith(ANSWER_KEY));
  const at = answered >= 0 ? answered : items.findLastIndex((item) => item.kind === "runtime");
  if (at < 0) return [...items, row];
  return [...items.slice(0, at + 1), row, ...items.slice(at + 1)];
}
