import { useEffect, useState } from "react";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { giveFocusBack } from "../../shared/ui/kit/focusGivenBack";
import { useEditStore } from "./editStore";

const rowOf = (id: string) => document.querySelector<HTMLElement>(`[data-pipeline-row="${CSS.escape(id)}"]`);

/**
 * #774 — inline rename of a row of the Pipelines tab, as the run rows have: the
 * name flips into an input; Enter/blur commits, Escape cancels. The store
 * action drives everything (daemon rename, list refresh, open-tab rekey); a
 * refusal (409 collision, active runs) is silently swallowed like every other
 * row action, the list simply stays as it was.
 */
export function usePipelineRename() {
  const renamePipeline = useEditStore((s) => s.renamePipeline);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [value, setValue] = useState("");
  /** A pipeline renamed while its row had the focus. */
  const [renamed, setRenamed] = useState<{ id: string } | null>(null);

  // A new name is a new id, thus a new row: the focus the old one took with it
  // goes to the new one. Lost only: a focus the user moved meanwhile stays.
  useEffect(() => {
    if (renamed && (!document.activeElement || document.activeElement === document.body)) giveFocusBack(rowOf(renamed.id));
  }, [renamed]);

  function start(p: PipelineListEntry) {
    setRenamingId(p.id);
    setValue(p.name);
  }

  function cancel() {
    setRenamingId(null);
    setValue("");
  }

  async function commit() {
    const id = renamingId;
    const name = value.trim();
    cancel();
    if (!id || !name) return;
    const row = rowOf(id);
    const held = () => row !== null && row.contains(document.activeElement);
    // Enter gave it the focus already; a click on the row commits on the blur,
    // and gives it right after.
    const focused = held() || new Promise<boolean>((resolve) => setTimeout(() => resolve(held())));
    try {
      const newId = await renamePipeline(id, name);
      // A Rename of the same row, started meanwhile, goes on under the new id.
      setRenamingId((current) => (current === id ? newId : current));
      if (await focused) setRenamed({ id: newId });
    } catch {
      // 409 (name/file collision, active runs) and network errors: the row
      // stays under its current name.
    }
  }

  return { renamingId, value, setValue, start, commit, cancel };
}
