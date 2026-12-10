export type Cell = string | number;
export type SortDir = "asc" | "desc";
export interface TableSort {
  col: number;
  dir: SortDir;
}

/** A header click: ascending, then descending, then the agent's own order. */
export function nextSort(cur: TableSort | null, col: number): TableSort | null {
  if (!cur || cur.col !== col) return { col, dir: "asc" };
  return cur.dir === "asc" ? { col, dir: "desc" } : null;
}

function compare(a: Cell | undefined, b: Cell | undefined): number {
  if (a === undefined || a === "") return b === undefined || b === "" ? 0 : 1;
  if (b === undefined || b === "") return -1;
  if (typeof a === "number" && typeof b === "number") return a - b;
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: "base" });
}

/** The rows ordered by a column; a stable copy, empty cells last either way. */
export function sortRows<T extends readonly Cell[]>(rows: readonly T[], sort: TableSort | null): T[] {
  if (!sort) return [...rows];
  const sign = sort.dir === "asc" ? 1 : -1;
  return [...rows].sort((r1, r2) => {
    const a = r1[sort.col];
    const b = r2[sort.col];
    const empty = (v: Cell | undefined) => v === undefined || v === "";
    if (empty(a) || empty(b)) return compare(a, b);
    return sign * compare(a, b);
  });
}
