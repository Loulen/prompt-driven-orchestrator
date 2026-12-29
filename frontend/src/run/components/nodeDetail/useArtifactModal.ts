import { useCallback, useMemo, useState } from "react";
import type { nodeIterationTimings } from "../../model/iterationDuration";
import type { ArtifactSource } from "../MarkdownArtifactModal";
import type { ModalState } from "./types";

/** The artifact a node's panel shows in its modal, if any: what it reads and how it closes. */
export function useArtifactModal(
  nodeId: string,
  iterations: ReturnType<typeof nodeIterationTimings>,
  selectedIter: number,
) {
  const [modal, setModal] = useState<ModalState | null>(null);
  // #369: the I/O poll re-renders this panel every tick (1s live, 5s settled).
  // An inline `source` object handed the modal a fresh reference each tick; its
  // fetch effect keyed on it re-ran and emptied the body (mermaid flicker).
  // Memoize on the structural keys so the reference stays stable across ticks.
  const modalSource = useMemo<ArtifactSource | null>(() => {
    if (!modal) return null;
    return !modal.single && iterations.length > 1
      ? {
          kind: "iter-nav",
          nodeId,
          portKind: modal.portKind,
          iterations,
          initialIter: selectedIter,
        }
      : { kind: "static", files: modal.files };
  }, [modal, iterations, nodeId, selectedIter]);

  // #369: a stable `onClose` (setModal is a stable useState setter, so no deps).
  // The panel re-renders on every I/O poll tick; an inline `() => setModal(null)`
  // handed the modal a fresh prop each tick, re-rendering it needlessly. A constant
  // identity lets the modal's memoised markdown props do their job (no diagram
  // remount, no flicker).
  const closeModal = useCallback(() => setModal(null), []);
  return { modal, setModal, modalSource, closeModal };
}
