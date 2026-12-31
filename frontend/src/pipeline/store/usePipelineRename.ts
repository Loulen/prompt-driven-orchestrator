import { useEffect, useRef, useState } from "react";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { useEditStore } from "./editStore";

/**
 * #774: the inline rename of a row of the Pipelines tab. The store action
 * drives everything (daemon rename, list refresh, open tab rekeyed). A refusal
 * (409 collision, active Runs) is swallowed like every other row action: the
 * list stays as it was.
 *
 * A rename changes the id of the Pipeline, so its row leaves the list and
 * another comes: when the first held the focus, the second takes it (CORE-773).
 */
export function usePipelineRename() {
  const renamePipeline = useEditStore((s) => s.renamePipeline);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [value, setValue] = useState("");
  /** The Pipeline whose row left the list with the focus. */
  const left = useRef<string | null>(null);
  const [renamed, setRenamed] = useState<{ from: string; to: string } | null>(null);

  // Once the list shows the new row.
  useEffect(() => {
    if (!renamed || left.current !== renamed.from) return;
    left.current = null;
    // The person moved it meanwhile: it stays there.
    if (document.activeElement !== null && document.activeElement !== document.body) return;
    document
      .querySelector<HTMLElement>(`[data-pipeline-row="${renamed.to}"]`)
      ?.focus({ preventScroll: true });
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
    left.current = null;
    try {
      const to = await renamePipeline(id, name);
      if (to !== id) setRenamed({ from: id, to });
    } catch {
      // 409 (name or file collision, active Runs) and network errors: the row
      // stays under its current name.
    }
  }

  return {
    renamingId,
    value,
    setValue,
    start,
    commit,
    cancel,
    /** The row of this Pipeline left the list while it held the focus. */
    rowLeft: (id: string) => {
      left.current = id;
    },
  };
}
