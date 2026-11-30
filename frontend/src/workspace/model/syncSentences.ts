/** The plain sentences the sync popover and the fast-forward card say (#802, #803). */

import { relativeLong } from "../../shared/ui/kit/relativeDateFormat";

/** `~/…/prompt-driven-orchestrator` — a path the popover can fit on one line. */
export function shortPath(path: string, keep = 2): string {
  const parts = path.split("/").filter(Boolean);
  if (parts.length <= keep) return path;
  return `…/${parts.slice(-keep).join("/")}`;
}

/** "Fetched 3 min ago." / "Never fetched." */
export function fetchedSentence(lastFetchAt: string | null): string {
  const age = relativeLong(lastFetchAt);
  return age ? `Fetched ${age}.` : "Never fetched.";
}
