/**
 * The Status icon's drawing (CORE-318, ADR draft « le Status icon est un
 * engrenage générique »): a gear — the outline of lucide's `Settings`, without
 * its centre circle — in the status tone's colour, with the status's glyph in
 * its centre. Only running turns, slowly, and all running gears of a screen at
 * the same angle; `prefers-reduced-motion` stops them (kit.css `d-status-spin`).
 *
 * Distinct from Acogni's gear (the logo, Settings' icon): no triangle here.
 */
import { useCallback, type ReactNode } from "react";
import { listenGearStarts, statusStroke, syncGearPhase, type StatusGlyph } from "./statusGlyph";

/** The outline of lucide's `Settings` (1.14), its first path. */
const GEAR =
  "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915";

/** The static glyphs drawn over the gear, on lucide's 24 grid. */
const GLYPHS: Record<Exclude<StatusGlyph, "hub" | "none">, ReactNode> = {
  check: <path d="m9 12 2 2 4-4" />,
  question: (
    <>
      <path d="M10 10a2 2 0 1 1 2.8 1.83c-.5.22-.8.6-.8 1.17" />
      <path d="M12 15.6h.01" />
    </>
  ),
  cross: (
    <>
      <path d="m14.5 9.5-5 5" />
      <path d="m9.5 9.5 5 5" />
    </>
  ),
  arrow: (
    <>
      <path d="m12 15 3-3-3-3" />
      <path d="M9 12h6" />
    </>
  ),
  stop: <rect x="9.5" y="9.5" width="5" height="5" rx="1" />,
  pause: (
    <>
      <path d="M10.5 9.5v5" />
      <path d="M13.5 9.5v5" />
    </>
  ),
  slash: <path d="m9.5 14.5 5-5" />,
  hourglass: <path d="M9.5 9h5l-5 6h5z" />,
  clock: <path d="M12 9v3l2 1.5" />,
  archive: (
    <>
      <path d="M9 9.5h6" />
      <path d="M9.8 9.5v4.5a.5.5 0 0 0 .5.5h3.4a.5.5 0 0 0 .5-.5V9.5" />
      <path d="M11.2 11.8h1.6" />
    </>
  ),
};

/** A Status icon's gear: `label` names it (`role="img"`), or it is decorative. */
export function StatusGear({
  glyph,
  size,
  color,
  label,
}: {
  glyph: StatusGlyph;
  size: number;
  color: string;
  label?: string;
}) {
  const spinning = glyph === "hub";
  // Set on the element, not in render: the phase is set on the running
  // animation itself, and a render stays pure.
  const syncPhase = useCallback((g: SVGGElement | null) => {
    if (!g) return;
    listenGearStarts(g.ownerDocument);
    syncGearPhase(g);
  }, []);
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={color}
      strokeWidth={statusStroke(size)}
      strokeLinecap="round"
      strokeLinejoin="round"
      className="d-status-gear"
      data-status-glyph={glyph}
      style={{ flex: "none" }}
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
    >
      {label && <title>{label}</title>}
      <g ref={spinning ? syncPhase : undefined} className={spinning ? "d-status-spin" : undefined}>
        <path d={GEAR} />
        {spinning && <circle cx="12" cy="12" r="2.5" />}
      </g>
      {glyph !== "hub" && glyph !== "none" && GLYPHS[glyph]}
    </svg>
  );
}
