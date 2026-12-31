import { ArrowRight, LayoutTemplate } from "lucide-react";
import { Section } from "../../shared/ui/kit";
import "./inspect.css";
import { useEditStore } from "../store/editStore";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { RunBranches } from "../../shared/generated/RunBranches";
import { requalifyWhen } from "../../lib/whenClause";
import {
  carriedPorts,
  declaredOutputs,
  emergentInputs,
  inDeclarationOrder,
  withCarriedPorts,
} from "../../lib/edgePorts";
import { branchesOfEdges } from "../../run/model/branches";
import { resolveOutputLabels } from "../../lib/edgeLabels";
import { OutputsSection, RoutingSection } from "./EdgeDetailSections";
import { EdgeRunSection } from "./EdgeRunSection";
import { ConditionsSection } from "./EdgeConditionsSection";
import { LimitSection } from "./EdgeLimitSection";
import { Switch } from "./EdgeWhenControls";

interface Props {
  /** The Run the pipeline is shown on, with the branches it took once read. */
  run?: { branches: RunBranches | null } | null;
  /** Read, not edited (ADR-0085): what the Run did stays open to the reader. */
  locked?: boolean;
}

export default function EdgeDetailPanel({ run = null, locked = false }: Props) {
  const openTabs = useEditStore((s) => s.openTabs);
  const activeTabId = useEditStore((s) => s.activeTabId);
  const selection = useEditStore((s) => s.selection);
  const updateEdge = useEditStore((s) => s.updateEdge);

  const tab = openTabs.find((t) => t.id === activeTabId);
  const edgeIndex = selection.kind === "edge" ? selection.edgeIndex ?? null : null;
  const edge: EdgeDef | null =
    tab && edgeIndex != null ? tab.pipeline.edges[edgeIndex] ?? null : null;

  const sourceNode = edge
    ? tab!.pipeline.nodes.find((n) => n.id === edge.source.node)
    : null;
  const targetNode = edge
    ? tab!.pipeline.nodes.find((n) => n.id === edge.target.node)
    : null;

  // The outputs this edge carries (ADR-0073 / #843), and the ones its source
  // node declares — the checkbox list of the Outputs section.
  const ports = edge ? carriedPorts(edge.source) : [];
  const declared = edge ? declaredOutputs(tab!.pipeline, edge) : [];

  if (!tab || !edge || edgeIndex == null) return null;

  const handleTogglePort = (port: string) => {
    if (edgeIndex == null) return;
    const on = ports.includes(port);
    // At least one output is always carried (#843). Refusing the last tick is
    // the rule; the locked checkbox and its tooltip say so.
    if (on && ports.length === 1) return;
    const next = inDeclarationOrder(
      on ? ports.filter((p) => p !== port) : [...ports, port],
      declared,
    );
    updateEdge(edgeIndex, {
      source: withCarriedPorts(edge.source, next),
      // Ticking or unticking changes how the clause is spelled (bare ⇄
      // `port.field`), and a row reading a port that just left is re-pointed at
      // one still carried rather than left dangling.
      when: requalifyWhen(edge.when, ports, next),
    });
  };

  const fromName = sourceNode?.name ?? edge.source.node;
  const toName = targetNode?.name ?? edge.target.node;
  // The target side names the inputs the edge drops (CONTEXT.md, Edges): a
  // one-output edge lands under `target.port`, a wider one under each port's name.
  const inputs = emergentInputs(edge).map((i) => i.input);
  const route = `${fromName}.${ports.join("+")} → ${toName}.${inputs.join("+")}`;

  return (
    <aside className="ei" data-testid="edge-detail-panel">
      {/* Header — route. The route line names every carried output. */}
      <div className="ei-bar">
        <span className="ei-bar__title">
          <ArrowRight size={14} strokeWidth={1.5} aria-hidden />
          <span className="ei-trunc" title={fromName}>
            {fromName}
          </span>
          <span className="ei-bar__sub" data-testid="edge-route-ports">
            .{ports.join("+")}
          </span>
          <ArrowRight size={12} strokeWidth={1.5} aria-hidden />
          <span className="ei-trunc" title={toName}>
            {toName}
          </span>
        </span>
      </div>
      <div className="ei-idline" title={route} data-testid="edge-route-line">
        {route}
      </div>

      {run && (
        <EdgeRunSection
          key={edgeIndex}
          branch={branchesOfEdges(tab.pipeline.edges, run.branches)[edgeIndex]}
          nameOf={(id) => tab.pipeline.nodes.find((n) => n.id === id)?.name || id}
        />
      )}

      <fieldset disabled={locked} className="contents" data-testid="inspector-locked" data-locked={locked}>
      {/* Outputs (#843): what the edge CARRIES comes before
          when it fires and how it is routed. One edge, one firing, one
          emergent input per carried port (ADR-0073). */}
      <Section title="Outputs" count={ports.length} flush>
        <OutputsSection declared={declared} carried={ports} targetName={toName} onToggle={handleTogglePort} />
      </Section>

      {edge.limit === true ? (
        <LimitSection edge={edge} onRemoveCondition={() => updateEdge(edgeIndex, { when: null, else: false })} />
      ) : (
        <ConditionsSection
          tabId={tab.id}
          pipeline={tab.pipeline}
          edge={edge}
          edgeIndex={edgeIndex}
          ports={ports}
          updateEdge={updateEdge}
        />
      )}

      {/* Routing — orthogonal edge shaping (#154, design screen 14). The
          per-edge "Re-route automatically" reset lives here, not on the canvas. */}
      <Section title="Routing">
        <RoutingSection
          edge={edge}
          onResetAuto={() => {
            if (edgeIndex == null) return;
            // Drop the pinned route: back to deterministic right-angle auto.
            updateEdge(edgeIndex, { mode: "auto", waypoints: null });
          }}
        />
      </Section>

      {/* Display (#845) — how this edge is DRAWN: whether its carried
          outputs are named on the canvas, and whether it passes over or
          under the node cards. Both are layout: they travel in the file but
          never move the library star. */}
      <Section
        title="Display"
        aside={
          <span
            className="ei-ic"
            role="img"
            aria-label="Layout only"
            title="Layout only: saved in the file, ignored by the semantic diff"
            data-testid="display-layout-note"
          >
            <LayoutTemplate size={12} strokeWidth={1.5} aria-hidden />
          </span>
        }
      >
        <div data-testid="display-section">
          <Switch
            label="Labels"
            // "· default" means UNSET — the toggle follows the source node's
            // declared output count. It disappears as soon as the author
            // decides, even if they decide on the same value.
            note={edge.show_output_labels == null ? "· default" : undefined}
            on={resolveOutputLabels(edge.show_output_labels, declared.length)}
            onToggle={(next) => {
              if (edgeIndex == null) return;
              // Toggling back to the derived default writes the value rather
              // than clearing it: the author has now decided, and adding a
              // second output to the source node must not silently flip the
              // labels back on.
              updateEdge(edgeIndex, { show_output_labels: next });
            }}
            testId="toggle-output-labels"
            title="Output labels: the name of each carried output near the arrow's base"
          />
          <Switch
            label="Under nodes"
            on={edge.below_nodes === true}
            onToggle={(next) => {
              if (edgeIndex == null) return;
              updateEdge(edgeIndex, { below_nodes: next });
            }}
            testId="toggle-under-nodes"
            title="Draw under nodes: edges draw above nodes by default"
          />
        </div>
      </Section>
      </fieldset>
    </aside>
  );
}

