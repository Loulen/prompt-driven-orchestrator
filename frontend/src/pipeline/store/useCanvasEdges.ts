import { useEffect, useMemo } from "react";
import type { Edge } from "@xyflow/react";
import type { RunState } from "../../shared/generated/RunState";
import { branchesOfEdges } from "../../run/model/branches";
import { useFollowedRunBranches } from "../../run/store/useRunBranches";
import { deriveEditEdges } from "../components/editEdgeDerivation";
import type { EditorPipelineDef } from "../model/pipeline";

/** Draws the edges of `shown`; on a Run, with the branches its latest lap took. */
export function useCanvasEdges(shown: EditorPipelineDef | null | undefined, run: RunState | null, setEdges: (edges: Edge[]) => void) {
  const branches = useFollowedRunBranches(run?.run_id);
  const edges = useMemo(
    () => (shown ? deriveEditEdges(shown, run, branchesOfEdges(shown.edges, branches)) : []),
    [shown, run, branches],
  );
  useEffect(() => {
    setEdges(edges);
  }, [edges, setEdges]);
}
