import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import type { TourRect } from "../../hooks/tour/tourView";
import { relayWheel } from "../../lib/tourScroll";
import { blockerRects } from "../../lib/tourPlacement";
import { cssViewport } from "../../shared/ui/zoom";

/**
 * The **Projecteur** (#823, CONTEXT.md § « Tours guidés ») — the overlay that dims
 * everything except the step's target and swallows the clicks that land elsewhere.
 *
 * It is built from four blockers (above / below / left / right of the hole) rather
 * than one dimmed sheet with a CSS mask, for one reason that decides everything: a
 * hole punched with a mask still eats the click. Four real elements leave the hole
 * *physically empty*, so the target below receives the user's click exactly as it
 * would outside a tour — the tour never has to forward or synthesise a gesture.
 *
 * It sits above modals and portal menus on purpose (`z-[120]`, one layer over the
 * `z-[70]` ceiling the rest of the app uses): a tour that guides through a dialog
 * has to dim around that dialog, not disappear behind it.
 *
 * The blockers swallow clicks, and ONLY clicks (#837). A wheel gesture over the
 * dim is relayed to whatever scrolls beneath it: a tour that pointed at one row
 * of a modal must still let the reader scroll the rest of that modal.
 */

interface Props {
  /** The lit rectangle. `null` dims the whole window (target missing / end card). */
  hole: TourRect | null;
  /**
   * On a step inside an open menu, the menu's box. The blockers are cut around
   * THIS instead of the hole, so every option stays clickable — a tour points at
   * the right one, it does not forbid the others (spec #821, story 17).
   */
  zone?: TourRect | null;
  /**
   * The zone IS the step's target (#825) — a whole panel to roam in rather than a
   * control to hit. The dim lightens, and the ring gives way to the dashed
   * outline: a ring around six hundred pixels reads as "click this", and the one
   * step that lights a panel is the one with nothing to click.
   */
  wide?: boolean;
  /**
   * Read-only areas lit beside the hole (#911): the panel a gesture opened. They
   * are left uncovered like the hole — the reader scrolls and switches tabs in
   * them — and the tour's guard (`lib/tourReadOnly.ts`) keeps their values
   * unchanged. With any of these the four blockers give way to a cut of the
   * viewport around every opening.
   */
  lit?: TourRect[];
  /** Clicking the dim quits nothing; it is absorbed. The popover goes here. */
  children?: ReactNode;
}

function blockerStyle(rect: TourRect | null, side: "top" | "bottom" | "left" | "right") {
  if (!rect) return undefined;
  switch (side) {
    case "top":
      return { top: 0, left: 0, right: 0, height: Math.max(0, rect.top) };
    case "bottom":
      return { top: rect.top + rect.height, left: 0, right: 0, bottom: 0 };
    case "left":
      return { top: rect.top, left: 0, width: Math.max(0, rect.left), height: rect.height };
    case "right":
      return { top: rect.top, left: rect.left + rect.width, right: 0, height: rect.height };
  }
}

const NO_LIT: TourRect[] = [];

/** Takes the focus off whatever holds it, the way a press elsewhere would. */
function blurActive() {
  const active = document.activeElement;
  if (active instanceof HTMLElement && active !== document.body) active.blur();
}

/** The window's size, kept current: the multi-opening cut is laid out in the
 *  app's CSS pixels, like the rects it is given. */
function useViewport() {
  const [size, setSize] = useState(cssViewport);
  useEffect(() => {
    const onResize = () => setSize(cssViewport());
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  return size;
}

export default function Projecteur({ hole, zone, wide, lit = NO_LIT, children }: Props) {
  // The cut-out the blockers leave open. A soft step opens the whole menu.
  const opening = zone ?? hole;
  const dim = wide ? "bg-dim-soft" : "bg-dim";
  const rootRef = useRef<HTMLDivElement>(null);
  const viewport = useViewport();
  const absorb = {
    onClick: (e: MouseEvent) => e.preventDefault(),
    // Cancelling the press also cancels the browser's focus move, so the focus is
    // released by hand: a field typed into applies its draft on that blur, as on
    // a click anywhere else in the app. The tour card keeps the focus (CORE-227).
    onMouseDown: (e: MouseEvent) => {
      e.preventDefault();
      blurActive();
    },
  };

  // The wheel goes through, the click does not (#837). A native, non-passive
  // listener: React registers `onWheel` passively, and a passive handler cannot
  // cancel the browser's own scroll — which on Chromium already reaches the
  // modal by accident, so relaying without cancelling would scroll it twice.
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const onWheel = (e: WheelEvent) => {
      const target = e.target instanceof Element ? e.target : null;
      // Only the dim relays. The popover (a child of this root) keeps its own
      // scrolling, and the hole is empty — a wheel there never reaches us.
      if (!target?.hasAttribute("data-projecteur-blocker")) return;
      e.preventDefault();
      relayWheel(root, e);
    };
    root.addEventListener("wheel", onWheel, { passive: false });
    return () => root.removeEventListener("wheel", onWheel);
  }, []);

  // `overflow-hidden` on the root: a target that is momentarily off-screen puts
  // its ring and its bottom blocker thousands of pixels down, and an overlay that
  // grew to match would hand the page a scroll range that belongs to nothing.
  return (
    <div ref={rootRef} className="pointer-events-none fixed inset-0 z-[120] overflow-hidden" data-testid="projecteur">
      {lit.length > 0 ? (
        // Several openings (#911): the viewport cut around each of them.
        blockerRects(opening ? [opening, ...lit] : lit, viewport).map((rect) => (
          <div
            key={`${rect.left}:${rect.top}`}
            data-testid="projecteur-blocker"
            data-projecteur-blocker=""
            className={`pointer-events-auto absolute ${dim}`}
            style={{ top: rect.top, left: rect.left, width: rect.width, height: rect.height }}
            {...absorb}
          />
        ))
      ) : opening ? (
        (["top", "bottom", "left", "right"] as const).map((side) => (
          <div
            key={side}
            data-testid={`projecteur-blocker-${side}`}
            data-projecteur-blocker=""
            className={`pointer-events-auto absolute ${dim}`}
            style={blockerStyle(opening, side)}
            // Absorbed, not acted on: a stray click during a tour should do
            // nothing at all — not quit, not advance, not reach the app.
            {...absorb}
          />
        ))
      ) : (
        <div
          data-testid="projecteur-blocker-all"
          data-projecteur-blocker=""
          className={`pointer-events-auto absolute inset-0 ${dim}`}
          {...absorb}
        />
      )}

      {/* The read-only areas: lit, outlined so the eye finds them, never a wall. */}
      {lit.map((rect) => (
        <div
          key={`lit:${rect.left}:${rect.top}`}
          data-testid="projecteur-lit"
          className="pointer-events-none absolute rounded-md border border-dashed border-primary/30"
          style={{ top: rect.top, left: rect.left, width: rect.width, height: rect.height }}
        />
      ))}

      {/* The dashed zone of a portal menu — a hint, never a wall. */}
      {zone && (
        <div
          data-testid="projecteur-zone"
          className="pointer-events-none absolute rounded-md border border-dashed border-primary/30"
          style={{ top: zone.top, left: zone.left, width: zone.width, height: zone.height }}
        />
      )}

      {/* The ring on the target itself. Never interactive: it must not stand
          between the pointer and the thing the instruction points at. */}
      {hole && !wide && (
        <div
          data-testid="projecteur-hole"
          className="pointer-events-none absolute rounded-md ring-2 ring-primary"
          style={{ top: hole.top, left: hole.left, width: hole.width, height: hole.height }}
        />
      )}

      {children}
    </div>
  );
}
