import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Maximize2, Minimize2, MessageSquareQuote, RotateCcw, ZoomIn, ZoomOut } from "lucide-react";
import { Button, IconButton } from "../../../../shared/ui/kit";
import { askAboutText } from "../../../model/askAbout";
import {
  layoutArchitecture,
  type ArchGroupSpec,
  type ArchEdgeSpec,
  type ArchNodeSpec,
  type EdgeKind,
  type PlacedNode,
} from "../../../model/architectureLayout";
import { useInjectedActions } from "./InjectedActions";
import { useComponentFrame } from "./frame";
import { FrameTools } from "./FrameTools";
import { useNarrowScreen } from "../../../../hooks/usePanelCollapse";

const STATUS_LABEL = { exists: "exists", new: "to build", adapt: "to adapt", event: "event", external: "external" } as const;
const KINDS: { kind: EdgeKind; label: string }[] = [
  { kind: "call", label: "Call" },
  { kind: "event", label: "Event" },
  { kind: "return", label: "Return" },
  { kind: "optional", label: "Optional" },
];
const MIN_K = 0.4;
const MAX_K = 2.5;
const STEP = 1.25;
/** Below this, a fitted diagram is too small to read on a phone: it scrolls instead. */
const READABLE_K = 0.85;
/** Full screen may fit tighter, but never below this: smaller text is unreadable (phone). */
const FULL_MIN_K = 0.7;
/** Full screen enlarges a small diagram to fill the screen, up to this. */
const FULL_MAX_K = 1.6;

const clamp = (k: number) => Math.min(MAX_K, Math.max(MIN_K, k));

/**
 * The injected « Architecture » diagram (CORE-469): nested groups, nodes,
 * typed edges, a legend, the detail of a part on click and « Ask about » that
 * only fills the Réponse box. Buttons zoom; the wheel zooms in full screen
 * only, so it never captures the page's scroll. Drawn from structure, laid
 * out by `layoutArchitecture`; nothing the agent wrote is run (ADR-0028).
 */
export default function InjectedArchitecture({
  nodes,
  edges,
  groups,
  title,
}: {
  nodes: readonly ArchNodeSpec[];
  edges?: readonly ArchEdgeSpec[];
  groups?: readonly ArchGroupSpec[];
  title?: string;
}) {
  const wide = useMemo(() => layoutArchitecture({ nodes, edges, groups }), [nodes, edges, groups]);
  const tall = useMemo(() => layoutArchitecture({ nodes, edges, groups, direction: "TB" }), [nodes, edges, groups]);
  const actions = useInjectedActions();
  const frame = useComponentFrame();
  // A phone's frame, in the thread or enlarged, fits the diagram to its width (CORE-484).
  const fitsWidth = useNarrowScreen() && frame !== null;
  const [selected, setSelected] = useState<string | null>(null);
  const [full, setFull] = useState(false);
  const [zoom, setZoom] = useState<number | null>(null); // null: the fitted view
  const viewport = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });

  useLayoutEffect(() => {
    const el = viewport.current;
    if (!el) return;
    const read = () => setSize({ w: el.clientWidth, h: el.clientHeight });
    read();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, [full]);

  // Scale at which a layout fits: full screen uses the whole screen (up to FULL_MAX_K), the thread only shrinks.
  const scaleOf = (l: { width: number; height: number }) =>
    full ? Math.min(FULL_MAX_K, size.w / l.width, size.h > 0 ? size.h / l.height : Infinity) : Math.min(1, size.w / l.width);
  // Left-to-right by default; top-to-bottom when that is clearly more readable in the room available
  // (narrow column); a phone's frame takes whichever direction reads larger.
  const measured = size.w > 0 && wide.width > 0 && wide.height > 0 && tall.width > 0 && tall.height > 0;
  const layout = measured && scaleOf(tall) > scaleOf(wide) * (fitsWidth ? 1 : 1.15) ? tall : wide;
  const ready = layout.width > 0 && layout.height > 0 && size.w > 0;
  // A phone's frame fits the diagram to its width, no readable floor, nothing cut: zooming in is the
  // tools' (in Expand's panel, CORE-484).
  const floor = full ? FULL_MIN_K : fitsWidth ? MIN_K : READABLE_K;
  const fitted = !ready ? 1 : clamp(Math.max(floor, scaleOf(layout)));
  const k = zoom ?? fitted;

  useEffect(() => {
    if (!full) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setFull(false);
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [full]);

  // The wheel zooms in full screen only; a non-passive listener to hold the page still.
  useEffect(() => {
    const el = viewport.current;
    if (!full || !el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      setZoom((z) => clamp((z ?? fitted) * (e.deltaY < 0 ? STEP : 1 / STEP)));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [full, fitted]);

  const picked = layout.nodes.find((n) => n.spec.id === selected)?.spec ?? layout.groups.find((g) => g.spec.id === selected)?.spec ?? null;
  const used = KINDS.filter((x) => layout.edges.some((e) => e.kind === x.kind));
  const statuses = [...new Set(layout.nodes.map((n) => n.spec.status).filter((s): s is NonNullable<typeof s> => !!s))];

  // In the thread's frame, the zoom tools sit in its header (CORE-482); full screen brings its own bar.
  const toolsInHeader = frame !== null && !full;
  // A phone's frame leaves them to Expand, whose panel has room for them (CORE-484).
  const noTools = toolsInHeader && frame.toolsInExpand === true;
  const tools = (
    <div className="inj-arch__tools" role="toolbar" aria-label="Diagram zoom">
      <IconButton icon={ZoomIn} label="Zoom in" size="sm" onClick={() => setZoom(clamp(k * STEP))} disabledReason={k >= MAX_K ? "Largest zoom reached." : undefined} data-testid="arch-zoom-in" />
      <IconButton icon={ZoomOut} label="Zoom out" size="sm" onClick={() => setZoom(clamp(k / STEP))} disabledReason={k <= MIN_K ? "Smallest zoom reached." : undefined} data-testid="arch-zoom-out" />
      <IconButton icon={RotateCcw} label="Reset" size="sm" onClick={() => setZoom(null)} disabledReason={zoom === null ? "The diagram is at its starting view." : undefined} data-testid="arch-reset" />
      <IconButton
        icon={full ? Minimize2 : Maximize2}
        label={full ? "Exit full screen" : "Full screen"}
        size="sm"
        onClick={() => setFull((f) => !f)}
        data-testid="arch-fullscreen"
      />
    </div>
  );

  return (
    <figure
      className="inj-arch"
      data-full={full ? "" : undefined}
      data-framed={frame !== null ? "" : undefined}
      data-testid="injected-architecture"
    >
      {noTools ? null : toolsInHeader ? (
        <FrameTools>{tools}</FrameTools>
      ) : (
        <div className="inj-arch__bar">
          {title && <figcaption className="inj-arch__title">{title}</figcaption>}
          {tools}
        </div>
      )}
      <div ref={viewport} className="inj-arch__viewport" data-testid="arch-viewport">
        <div className="inj-arch__sizer" style={{ width: layout.width * k, height: layout.height * k }}>
          <div className="inj-arch__stage" style={{ width: layout.width, height: layout.height, transform: `scale(${k})` }} data-zoom={k} data-testid="arch-stage">
            {layout.groups.map((g) => (
              <button
                key={g.spec.id}
                type="button"
                className="inj-arch__group"
                style={{ left: g.x, top: g.y, width: g.w, height: g.h }}
                data-depth={g.depth % 3}
                data-selected={selected === g.spec.id ? "" : undefined}
                aria-pressed={selected === g.spec.id}
                onClick={() => setSelected(selected === g.spec.id ? null : g.spec.id)}
                data-testid={`arch-group-${g.spec.id}`}
              >
                <span className="inj-arch__grouptitle">
                  {g.spec.title}
                  {g.spec.count != null && <span className="inj-arch__count">{g.spec.count}</span>}
                </span>
              </button>
            ))}
            <svg className="inj-arch__edges" width={layout.width} height={layout.height} aria-hidden="true">
              <defs>
                {KINDS.map((x) => (
                  <marker key={x.kind} id={`arch-arrow-${x.kind}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
                    <path d="M0,0 L10,5 L0,10 z" className={`inj-arch__arrow inj-arch__arrow--${x.kind}`} />
                  </marker>
                ))}
              </defs>
              {layout.edges.map((e, i) => (
                <g key={i} data-testid="arch-edge" data-kind={e.kind}>
                  <path d={e.path} className={`inj-arch__edge inj-arch__edge--${e.kind}`} markerEnd={`url(#arch-arrow-${e.kind})`} />
                </g>
              ))}
            </svg>
            {layout.nodes.map((n) => (
              <NodeCard key={n.spec.id} placed={n} selected={selected === n.spec.id} onSelect={() => setSelected(selected === n.spec.id ? null : n.spec.id)} />
            ))}
            {/* Labels sit above the nodes so a node never hides one. */}
            <svg className="inj-arch__edges" width={layout.width} height={layout.height} aria-hidden="true">
              {layout.edges.map(
                (e, i) =>
                  e.label && (
                    <text key={i} x={e.label.x} y={e.label.y} className="inj-arch__edgelabel" textAnchor="middle" data-testid="arch-edge-label">
                      {e.spec.label}
                    </text>
                  ),
              )}
            </svg>
          </div>
        </div>
      </div>
      {(used.length > 0 || statuses.length > 0) && (
        <ul className="inj-arch__legend" aria-label="Legend" data-testid="arch-legend">
          {used.map((x) => (
            <li key={x.kind}>
              <svg width="26" height="8" aria-hidden="true">
                <line x1="1" y1="4" x2="25" y2="4" className={`inj-arch__edge inj-arch__edge--${x.kind}`} />
              </svg>
              {x.label}
            </li>
          ))}
          {statuses.map((s) => (
            <li key={s}>
              <span className="inj-arch__dot" data-status={s} aria-hidden="true" />
              {STATUS_LABEL[s]}
            </li>
          ))}
        </ul>
      )}
      {picked && (
        <section className="inj-arch__detail" aria-label="Detail" data-testid="arch-detail">
          <h4>{picked.title}</h4>
          {"description" in picked && picked.description && <p>{picked.description}</p>}
          {"bullets" in picked && picked.bullets && picked.bullets.length > 0 && (
            <ul>
              {picked.bullets.map((b, i) => (
                <li key={i}>{b}</li>
              ))}
            </ul>
          )}
          {actions && (
            <Button
              size="sm"
              icon={MessageSquareQuote}
              onClick={() => {
                actions.prefillReply(askAboutText(picked.title));
                if (full) setFull(false);
              }}
              data-testid="arch-ask"
            >
              {`Ask about « ${picked.title} »`}
            </Button>
          )}
        </section>
      )}
    </figure>
  );
}

function NodeCard({ placed, selected, onSelect }: { placed: PlacedNode; selected: boolean; onSelect: () => void }) {
  const { spec } = placed;
  return (
    <button
      type="button"
      className="inj-arch__node"
      style={{ left: placed.x, top: placed.y, width: placed.w, height: placed.h }}
      data-status={spec.status}
      data-selected={selected ? "" : undefined}
      aria-pressed={selected}
      onClick={onSelect}
      data-testid={`arch-node-${spec.id}`}
    >
      <span className="inj-arch__nodetitle">{spec.title}</span>
      {spec.description && <span className="inj-arch__nodedesc">{spec.description}</span>}
      {spec.bullets?.map((b, i) => (
        <span key={i} className="inj-arch__bullet">
          {b}
        </span>
      ))}
      {(spec.status || spec.badges?.length) && (
        <span className="inj-arch__badges">
          {spec.status && (
            <span className="inj-arch__badge" data-status={spec.status}>
              {STATUS_LABEL[spec.status]}
            </span>
          )}
          {spec.badges?.map((b, i) => (
            <span key={i} className="inj-arch__badge">
              {b}
            </span>
          ))}
        </span>
      )}
    </button>
  );
}
