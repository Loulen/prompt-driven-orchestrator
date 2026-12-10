import { useEffect, useState } from "react";
import { fetchNodeIO, type FileInfo, type NodeIO, type PortIO } from "../api/nodes";
import type { LiveArtifactIO } from "../../shared/generated/LiveArtifactIO";
import { producedFiles } from "./chatWork";

const NO_LIVE: LiveArtifactIO[] = [];

/** `current`: the iteration the node is at; `all`: every iteration it ran. */
export type FilesScope = "current" | "all";

/** Ports of several iterations as one list: a port's files, deduplicated by path. */
export function mergePorts(lists: PortIO[][]): PortIO[] {
  const byName = new Map<string, PortIO>();
  for (const ports of lists) {
    for (const p of ports) {
      const held = byName.get(p.port);
      if (!held) {
        byName.set(p.port, { ...p, files: [...p.files] });
        continue;
      }
      const have = new Set(held.files.map((f: FileInfo) => f.path));
      held.files.push(...p.files.filter((f) => !have.has(f.path)));
      held.missing = held.missing && p.missing;
    }
  }
  return [...byName.values()];
}

/**
 * The live artifacts of several iterations as one list (CORE-490), in the order
 * of the iterations: each iteration writes its own `live/` folder, so an artifact
 * is told apart by its name and its path. A declared artifact an iteration did
 * not write shows once, « not produced », and only while no iteration wrote it.
 */
export function mergeLive(lists: readonly LiveArtifactIO[][]): LiveArtifactIO[] {
  const seen = new Set<string>();
  const produced = new Set<string>();
  const out: LiveArtifactIO[] = [];
  for (const list of lists) {
    for (const artifact of list) {
      const key = `${artifact.name}\n${artifact.path}`;
      if (seen.has(key)) continue;
      seen.add(key);
      if (producedFiles(artifact).length > 0) produced.add(artifact.name);
      out.push(artifact);
    }
  }
  const pending = new Set<string>();
  return out.filter((artifact) => {
    if (producedFiles(artifact).length > 0) return true;
    if (produced.has(artifact.name) || pending.has(artifact.name)) return false;
    pending.add(artifact.name);
    return true;
  });
}

/** The iterations the Files read: the current one, or every one from the first (iterations count from 1). */
export function filesIterations(iter: number, scope: FilesScope): number[] {
  if (scope === "current" || iter < 1) return [iter];
  return Array.from({ length: iter }, (_, i) => i + 1);
}

/**
 * The Files of the current node (CORE-463): its Inputs, Outputs and live artifacts (CORE-490), read through
 * the same `GET /runs/{id}/nodes/{node}/io` as the node's panel. Polled while the
 * node works (its files appear), read once otherwise.
 */
export function useChatFiles(
  runId: string | null,
  nodeId: string | null,
  iter: number,
  scope: FilesScope,
  live: boolean,
): { inputs: PortIO[]; outputs: PortIO[]; live: LiveArtifactIO[]; loaded: boolean } {
  const [io, setIo] = useState<{ key: string; inputs: PortIO[]; outputs: PortIO[]; live: LiveArtifactIO[] } | null>(null);
  const key = `${runId}/${nodeId}/${scope === "all" ? "all" : iter}`;

  useEffect(() => {
    if (!runId || !nodeId) return;
    let stop = false;
    const load = async () => {
      try {
        const iters = filesIterations(iter, scope);
        const results: NodeIO[] = await Promise.all(iters.map((i) => fetchNodeIO(runId, nodeId, i)));
        if (stop) return;
        setIo({
          key,
          inputs: mergePorts(results.map((r) => r.inputs)),
          outputs: mergePorts(results.map((r) => r.outputs)),
          live: mergeLive(results.map((r) => r.live ?? [])),
        });
      } catch {
        // A node that has not started has no I/O yet: the lists stay empty.
        if (!stop) setIo({ key, inputs: [], outputs: [], live: [] });
      }
    };
    void load();
    const timer = live ? setInterval(() => void load(), 4000) : null;
    return () => {
      stop = true;
      if (timer) clearInterval(timer);
    };
  }, [runId, nodeId, iter, scope, live, key]);

  const shown = io && io.key === key ? io : null;
  return { inputs: shown?.inputs ?? [], outputs: shown?.outputs ?? [], live: shown?.live ?? NO_LIVE, loaded: shown != null };
}
