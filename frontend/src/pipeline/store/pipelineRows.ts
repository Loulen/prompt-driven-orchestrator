/**
 * Which row of the Pipelines tab is which, across a Rename: the daemon gives a
 * renamed pipeline a new id, and its row stays the same one. What is typed in it
 * meanwhile (a second Rename), its focus and its selection go on.
 */

import { create } from "zustand";

interface PipelineRows {
  /** The pipelines renamed since the page loaded, oldest first: the id each got, and the key its row keeps. */
  renamed: readonly { id: string; key: string }[];
}

export const usePipelineRows = create<PipelineRows>(() => ({ renamed: [] }));

/** The key of the row of each id of `listed`: its own id, or the one its pipeline had first. Each differs. */
export function rowKeys(listed: readonly string[], renamed: PipelineRows["renamed"]): Map<string, string> {
  const ids = new Set(listed);
  const keys = new Map<string, string>();
  const taken = new Set<string>();
  const give = (id: string, key: string) => {
    keys.set(id, key);
    taken.add(key);
  };
  // The last Rename to an id, or of a key, is the one that holds.
  for (const { id, key } of [...renamed].reverse()) {
    if (ids.has(id) && !keys.has(id) && !taken.has(key)) give(id, key);
  }
  for (const id of ids) {
    if (keys.has(id)) continue;
    // Another pipeline took the id a renamed one left.
    let key = id;
    while (taken.has(key)) key += "'";
    give(id, key);
  }
  return keys;
}

let answered: Promise<unknown> = Promise.resolve();

/**
 * The daemon's answer to the Rename of the pipeline `id`, its row known under
 * its new id before anything else reads that answer. `listed`: the ids of the
 * list as it stands then.
 */
export function renamingRow<T extends { id?: string } | undefined>(
  id: string,
  listed: () => readonly string[],
  answer: Promise<T>,
): Promise<T> {
  const known = answer.then((result) => {
    const newId = result?.id;
    if (newId && newId !== id) {
      usePipelineRows.setState(({ renamed }) => ({
        renamed: [...renamed, { id: newId, key: rowKeys(listed(), renamed).get(id) ?? id }],
      }));
    }
    return result;
  });
  answered = Promise.allSettled([answered, known]);
  return known;
}

/** Once no Rename waits for the daemon: a list read meanwhile may hold a new id nobody can tell from a new pipeline. */
export const renamesAnswered = (): Promise<unknown> => answered;
