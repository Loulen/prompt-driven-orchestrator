import { useEffect, useState } from "react";
import { fetchNodeIO } from "../api/nodes";
import type { LiveArtifactIO } from "../../shared/generated/LiveArtifactIO";

/** How often a live section re-reads its live artifacts: writing one emits no Run event (ADR-0089). */
const POLL_MS = 3000;

const NONE: LiveArtifactIO[] = [];

/**
 * The live artifacts of one iteration of a node, for its section of the
 * Mode Chat's thread (CORE-490): read once, and again every few seconds while
 * the section is live. `enabled` false reads nothing (the page hands them).
 */
export function useSectionLive(
  runId: string,
  nodeId: string,
  iter: number,
  live: boolean,
  enabled: boolean,
): LiveArtifactIO[] {
  const key = `${runId}/${nodeId}/${iter}`;
  const [read, setRead] = useState<{ key: string; items: LiveArtifactIO[] } | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let stop = false;
    const load = () =>
      fetchNodeIO(runId, nodeId, iter)
        .then((io) => {
          if (!stop) setRead({ key, items: io.live ?? NONE });
        })
        .catch(() => {});
    void load();
    const timer = live ? setInterval(() => void load(), POLL_MS) : null;
    return () => {
      stop = true;
      if (timer) clearInterval(timer);
    };
  }, [runId, nodeId, iter, live, enabled, key]);
  return read && read.key === key ? read.items : NONE;
}
