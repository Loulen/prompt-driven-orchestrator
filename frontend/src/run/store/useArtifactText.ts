import { useEffect, useState } from "react";
import { fetchArtifact } from "../api/artifacts";

/** The reads of the latest versions, shared: the thread and the Files read a live artifact once per write. */
const reads = new Map<string, Promise<string>>();
const KEPT = 64;

function read(runId: string, path: string, version: string | null): Promise<string> {
  // No version, nothing tells a write from the next: read each time.
  if (version === null) return fetchArtifact(runId, path);
  const key = `${runId}\n${path}\n${version}`;
  let pending = reads.get(key);
  if (!pending) {
    pending = fetchArtifact(runId, path);
    // A failed read is not kept: the next asks again.
    pending.catch(() => reads.delete(key));
    reads.set(key, pending);
    if (reads.size > KEPT) reads.delete(reads.keys().next().value as string);
  }
  return pending;
}

/** Forget the shared reads (tests: a fixture's file changes without a new version). */
export function forgetArtifactReads(): void {
  reads.clear();
}

/**
 * The text of the artifact file at `path`, read again each time `version`
 * changes (a live artifact's `updated_at`); `null` until read, or without a
 * path. Two readers of the same version share one request.
 */
export function useArtifactText(runId: string, path: string | null, version: string | null): string | null {
  const [text, setText] = useState<{ path: string; text: string } | null>(null);
  useEffect(() => {
    if (!path) return;
    let cancelled = false;
    read(runId, path, version)
      .then((body) => {
        if (!cancelled) setText({ path, text: body });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [runId, path, version]);
  return text && text.path === path ? text.text : null;
}
