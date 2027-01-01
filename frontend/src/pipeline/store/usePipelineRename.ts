import { useMemo, useState } from "react";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { useEditStore } from "./editStore";
import { rowKeys, usePipelineRows } from "./pipelineRows";

/**
 * #774 — inline rename of a row of the Pipelines tab, as the run rows have: the
 * name flips into an input; Enter/blur commits, Escape cancels. The store
 * action drives everything (daemon rename, list refresh, open-tab rekey); a
 * refusal (409 collision, active runs) is silently swallowed like every other
 * row action, the list simply stays as it was.
 *
 * A new name is a new id, and the same row: it goes by its key (`keyOf`), so a
 * second Rename started before the daemon answered the first loses nothing.
 */
export function usePipelineRename() {
  const pipelines = useEditStore((s) => s.pipelines);
  const renamePipeline = useEditStore((s) => s.renamePipeline);
  const renamed = usePipelineRows((s) => s.renamed);
  const keys = useMemo(() => rowKeys(pipelines.map((p) => p.id), renamed), [pipelines, renamed]);
  const [renamingKey, setRenamingKey] = useState<string | null>(null);
  const [value, setValue] = useState("");

  const keyOf = (id: string) => keys.get(id) ?? id;

  function start(p: PipelineListEntry) {
    setRenamingKey(keyOf(p.id));
    setValue(p.name);
  }

  function cancel() {
    setRenamingKey(null);
    setValue("");
  }

  async function commit() {
    const id = pipelines.find((p) => keyOf(p.id) === renamingKey)?.id;
    const name = value.trim();
    cancel();
    if (!id || !name) return;
    try {
      await renamePipeline(id, name);
    } catch {
      // 409 (name/file collision, active runs) and network errors: the row
      // stays under its current name.
    }
  }

  return { keyOf, renamingKey, value, setValue, start, commit, cancel };
}
