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
 * The animation delay that puts a gear starting now at the clock's angle: every
 * running gear of a screen turns in phase, whenever it mounted.
 */
export const gearPhaseDelay = (now: number): string => `-${now % GEAR_TURN_MS}ms`;

/** The stroke of a status drawing: 2 at 12 px and below, 1.5 above. */
export const statusStroke = (size: number): number => (size <= 12 ? 2 : 1.5);
