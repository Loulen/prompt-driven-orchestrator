/** What the Status icon's gear carries and how it turns (`StatusGear`, CORE-318). */

/** What sits in the centre of the gear: the shape that carries the status. */
export type StatusGlyph =
  | "hub"
  | "none"
  | "check"
  | "question"
  | "cross"
  | "pause"
  | "stop"
  | "arrow"
  | "slash"
  | "hourglass"
  | "clock"
  | "archive";

/** One turn of a running gear, in ms (kit.css `d-status-spin`). */
export const GEAR_TURN_MS = 4000;

/**
 * The animation delay that puts a gear starting now at the clock's angle: the
 * fallback when the browser can't hand over the animation itself (no Web
 * Animations API).
 */
export const gearPhaseDelay = (now: number): string => `-${now % GEAR_TURN_MS}ms`;

/** The keyframes a running gear turns on (kit.css). */
export const GEAR_SPIN = "d-status-spin";

/**
 * Puts a running gear at the shared angle: its animation starts at the
 * document timeline's origin, so every running gear of a screen sits at the
 * same angle whenever its animation actually started (a heavy mount can start
 * it hundreds of ms after the element appeared). Without the Web Animations
 * API, falls back to a delay at the clock's angle.
 */
export function syncGearPhase(el: Element): void {
  const style = (el as HTMLElement | SVGElement).style;
  if (typeof el.getAnimations !== "function") {
    style.animationDelay = gearPhaseDelay(Date.now());
    return;
  }
  style.animationDelay = "";
  for (const a of el.getAnimations()) {
    if ((a as CSSAnimation).animationName === GEAR_SPIN && a.startTime !== 0) a.startTime = 0;
  }
}

let listening = false;

/**
 * Re-syncs a gear whose animation (re)starts after its mount (shown again
 * after `display: none`, reduced-motion lifted): once per document.
 */
export function listenGearStarts(doc: Document = document): void {
  if (listening) return;
  listening = true;
  doc.addEventListener(
    "animationstart",
    (e) => {
      if ((e as AnimationEvent).animationName === GEAR_SPIN && e.target instanceof Element) syncGearPhase(e.target);
    },
    true,
  );
}

/** The stroke of a status drawing: 2 at 12 px and below, 1.5 above. */
export const statusStroke = (size: number): number => (size <= 12 ? 2 : 1.5);
