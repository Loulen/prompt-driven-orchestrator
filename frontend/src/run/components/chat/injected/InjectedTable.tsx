import { useMemo, useState } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import { nextSort, sortRows, type Cell, type TableSort } from "../../../model/tableSort";
import { useComponentFrame } from "./frame";

/** The injected table (T4 Sortable): a click on a header sorts, no filter. */
export default function InjectedTable({
  columns,
  rows,
  title,
}: {
  columns: readonly string[];
  rows: readonly (readonly Cell[])[];
  title?: string;
}) {
  const [sort, setSort] = useState<TableSort | null>(null);
  const shown = useMemo(() => sortRows(rows, sort), [rows, sort]);
  // In the thread's frame, the frame's header says the caption.
  const framed = useComponentFrame() !== null;
  return (
    <figure className="inj-table" data-framed={framed ? "" : undefined} data-testid="injected-table">
      {title && !framed && <figcaption className="inj-table__title">{title}</figcaption>}
      <div className="inj-table__scroll">
        <table>
          <thead>
            <tr>
              {columns.map((c, i) => {
                const active = sort?.col === i ? sort.dir : null;
                return (
                  <th key={i} aria-sort={active === "asc" ? "ascending" : active === "desc" ? "descending" : "none"}>
                    <button type="button" onClick={() => setSort((s) => nextSort(s, i))} data-testid="injected-table-sort">
                      {c}
                      {active === "asc" && <ArrowUp size={12} aria-hidden="true" />}
                      {active === "desc" && <ArrowDown size={12} aria-hidden="true" />}
                    </button>
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            {shown.map((r, ri) => (
              <tr key={ri}>
                {columns.map((_, ci) => (
                  <td key={ci} data-num={typeof r[ci] === "number" ? "" : undefined}>
                    {r[ci] ?? ""}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}
