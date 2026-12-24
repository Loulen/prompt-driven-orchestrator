import type { RunListEntry } from "../shared/generated/RunListEntry";
import { at } from "./clock";

export const SHOP = "/home/me/shop";
export const API = "/home/me/api";
/** A Run of the shop, started and last heard of at 09:50, over at 09:55 when its status is an end. */
export const run = (run_id: string, over: Partial<RunListEntry> = {}): RunListEntry => ({
  run_id, name: run_id, pipeline_name: "ship", status: "running", stalled: false, started_at: at("09:50"), effective_repo: SHOP,
  ...(["completed", "failed", "halted", "skipped", "archived"].includes(over.status ?? "") ? { completed_at: at("09:55") } : {}),
  ...(over.status === "archived" ? { archived_at: at("09:58"), archived_from: "completed" } : {}),
  ...over,
});
