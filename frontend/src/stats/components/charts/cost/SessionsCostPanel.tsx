import { Fragment, useState, type ReactNode, type Ref } from "react";
import { Info } from "lucide-react";
import { formatCostAmount } from "../../../../run/model/costLabel";
import type { StatsCostAggregate } from "../../../../shared/generated/StatsCostAggregate";
import type { StatsOpenerCost } from "../../../../shared/generated/StatsOpenerCost";
import type { StatsSessionsCost } from "../../../../shared/generated/StatsSessionsCost";
import { Tooltip } from "../../../../shared/ui/tooltip";
import { EmptyNote, Panel } from "../common/ChartPrimitives";
import { TreeToggle } from "./CostTreeRows";

const APART_COPY =
  "The sessions opened outside pipelines and started in the period, whatever their status. No other figure of these Stats counts them.";

/** The way from the Pipelines' figures to the sessions'. */
export function SessionsApartLine({ onShow }: { onShow: () => void }) {
  return (
    <div className="sx-note" data-testid="stats-sessions-apart">
      Pipelines only: sessions outside pipelines are apart.{" "}
      <button type="button" className="sx-notelink" onClick={onShow}>
        See their cost
      </button>
    </div>
  );
}

function Figures({ of }: { of: StatsCostAggregate }) {
  return (
    <>
      <td className="sx-r">{of.executions}</td>
      <td className="sx-r">{formatCostAmount(of.usd, of.partial, of.estimated)}</td>
      <td className="sx-r">{formatCostAmount(of.median_usd, of.partial, of.estimated)}</td>
    </>
  );
}

/** An opener's kind, and under it, unfolded, each one its extension named. */
function OpenerRows({ row }: { row: StatsOpenerCost }) {
  const [open, setOpen] = useState(false);
  const foldable = row.origins.length > 0;
  return (
    <Fragment>
      <tr data-testid="stats-session-opener">
        <td>
          <span className="sx-name" title={`${row.kind} (${row.extension})`}>
            {foldable ? (
              <TreeToggle name={row.kind} open={open} onToggle={() => setOpen((o) => !o)} />
            ) : (
              <span className="sx-chev-gap" aria-hidden="true" />
            )}
            <span className="sx-ellipsis">{row.kind}</span>
          </span>
        </td>
        <Figures of={row} />
      </tr>
      {open &&
        row.origins.map((origin) => (
          <tr key={origin.link ?? origin.name} className="sx-sub" data-testid="stats-session-origin">
            <td>
              <span className="sx-name" title={origin.name}>
                <span className="sx-ellipsis">{origin.name}</span>
              </span>
            </td>
            <Figures of={origin} />
          </tr>
        ))}
    </Fragment>
  );
}

/**
 * What the Runs de session cost, by what opened them: a table of its own at the
 * foot of Cost, counted in no figure above it.
 */
export function SessionsCostPanel({ cost, ref }: { cost: StatsSessionsCost; ref?: Ref<HTMLDivElement> }) {
  const { total, by_opener } = cost;
  let body: ReactNode = <EmptyNote>No session outside pipelines in this period</EmptyNote>;
  if (total.executions > 0) {
    body = (
      <table className="sx-table sx-table--sessions">
        <thead>
          <tr>
            <th>Opened from</th>
            <th className="sx-r">Sessions</th>
            <th className="sx-r">Total</th>
            <th className="sx-r">Median per session</th>
          </tr>
        </thead>
        <tbody>
          {by_opener.map((row) => (
            <OpenerRows key={`${row.extension}/${row.kind}`} row={row} />
          ))}
        </tbody>
      </table>
    );
  }
  return (
    <div ref={ref} className="sx-apart" tabIndex={-1}>
      <Panel
        title="Sessions outside pipelines"
        count={total.executions}
        flush
        testid="stats-sessions-cost"
        aside={
          <span className="sx-note sx-apart__aside">
            <b className="sx-num">{formatCostAmount(total.usd, total.partial, total.estimated)}</b> not counted above
            <Tooltip content={APART_COPY} side="top">
              <span role="img" tabIndex={0} aria-label={APART_COPY} className="sx-info">
                <Info size={12} strokeWidth={1.5} />
              </span>
            </Tooltip>
          </span>
        }
      >
        {body}
      </Panel>
    </div>
  );
}
