import { useEditStore } from "../../pipeline/store/editStore";
import type { PipelineListEntry } from "../generated/PipelineListEntry";

/** The Pipeline of the library `name` names: its id, else its name (MT-15). */
export function findPipeline(pipelines: PipelineListEntry[], name: string): PipelineListEntry | null {
  return pipelines.find((p) => p.id === name) ?? pipelines.find((p) => p.name === name) ?? null;
}

/**
 * Whether the library holds the Pipeline `name` (its id, else its name), as
 * the app last read it (MT-15): `false` for a Pipeline deleted or renamed
 * since, `null` while the library is not read, or its read was refused. A
 * screen showing a link toward a Pipeline (`pipelineLink`) greys the name of
 * one the library no longer holds instead of offering a link that would only
 * toast « Pipeline not found ». Exported to the extensions by
 * `@pdo/extension-ui` (since 0.38).
 */
export function usePipelineKnown(name: string): boolean | null {
  const pipelines = useEditStore((s) => s.pipelines);
  const refused = useEditStore((s) => s.pipelinesRefused);
  if (refused !== null || pipelines.length === 0) return null;
  return findPipeline(pipelines, name) !== null;
}
