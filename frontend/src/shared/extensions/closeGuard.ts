/**
 * The Garde de fermeture of a page (ADR-0081, amendment IIP-11): a function the
 * page poses with `shell.setCloseGuard`, which the core asks, and waits for,
 * before any gesture of the user that leaves the page. `true` lets the gesture
 * go on, `false` keeps the page open; the page shows its own confirmation.
 *
 * One guard per place a page shows: the full-window shell of the top bar
 * (`topbar`) and the Settings' content pane (`settings`). Both can be mounted at
 * once for a moment (a page of the top bar opened over the Settings), so each
 * keeps its own.
 */

/** A page's answer to « may I close you? »: `true` closes, `false` keeps it open. */
export type CloseGuard = () => boolean | Promise<boolean>;

/** Where the guarded page shows. */
export type GuardSlot = "topbar" | "settings";

interface Posed {
  /** Who posed it: only its owner removes it (a page unmounting after the next one mounted). */
  owner: object;
  guard: CloseGuard;
}

/** A gesture waiting for a guard's answer: the guard's owner. */
interface Waiting {
  owner: object;
}

const posed: Record<GuardSlot, Posed | null> = { topbar: null, settings: null };
const waiting: Record<GuardSlot, Waiting | null> = { topbar: null, settings: null };

/** Pose (or, `null`, remove) the guard of `owner` at `slot`. An answer it owes still counts. */
export function setCloseGuard(slot: GuardSlot, owner: object, guard: CloseGuard | null): void {
  if (guard) posed[slot] = { owner, guard };
  else if (posed[slot]?.owner === owner) posed[slot] = null;
}

/**
 * The page of `owner` unmounted (the browser's Back, say): its guard falls, and the gesture
 * waiting for its answer is dropped, so the next gesture is no longer ignored.
 */
export function releaseCloseGuard(slot: GuardSlot, owner: object): void {
  setCloseGuard(slot, owner, null);
  if (waiting[slot]?.owner === owner) waiting[slot] = null;
}

/** Whether a gesture at `slot` waits for a guard's answer: a new one would be ignored. */
export function isLeaving(slot: GuardSlot): boolean {
  return waiting[slot] !== null;
}

/** Whether a guard is posed at `slot`. */
export function hasCloseGuard(slot: GuardSlot): boolean {
  return posed[slot] !== null;
}

/**
 * A gesture that leaves the page at `slot`: without a guard, `leave` runs at
 * once; with one, once it answers `true` (synchronously when it answers a
 * boolean). Only an explicit `false` keeps the page: a guard that throws or
 * rejects lets the gesture go on, its error in the console. A gesture made
 * while a guard is waiting is ignored; an answer that comes after its page
 * unmounted is dropped.
 */
export function requestLeave(slot: GuardSlot, leave: () => void, kept?: () => void): void {
  if (waiting[slot]) return;
  const current = posed[slot];
  if (!current) {
    leave();
    return;
  }
  const settle = (closes: boolean) => (closes ? leave() : kept?.());
  const failed = (error: unknown) => {
    console.error("The close guard of the page failed; the page closes.", error);
    leave();
  };
  let answer: boolean | PromiseLike<boolean>;
  try {
    answer = current.guard();
  } catch (error) {
    failed(error);
    return;
  }
  if (!isThenable(answer)) {
    settle(answer !== false);
    return;
  }
  const request: Waiting = { owner: current.owner };
  waiting[slot] = request;
  /** The answer counts only while its gesture still waits (its page did not unmount). */
  const answered = () => {
    if (waiting[slot] !== request) return false;
    waiting[slot] = null;
    return true;
  };
  answer.then(
    (value) => {
      if (answered()) settle(value !== false);
    },
    (error: unknown) => {
      if (answered()) failed(error);
    },
  );
}

function isThenable(value: unknown): value is PromiseLike<boolean> {
  return typeof (value as PromiseLike<boolean> | null)?.then === "function";
}

/** Forget every guard and every wait (tests). */
export function resetCloseGuards(): void {
  posed.topbar = null;
  posed.settings = null;
  waiting.topbar = null;
  waiting.settings = null;
}
