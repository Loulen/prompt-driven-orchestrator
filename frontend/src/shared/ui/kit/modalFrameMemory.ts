/**
 * The memory of the cadre de modale (CORE-273): per kind of modal and per
 * browser, its size, whether it is a Modale agrandie, and its Zoom de modale.
 * In the spirit of the UI scale (`lib/uiScale.ts`): stored under `pdo.*`,
 * read and written behind a guard, so a missing, corrupt or disabled store
 * gives the defaults and never an error; a store that refuses a write keeps
 * the state in memory for the session.
 *
 * Sizes are CSS pixels inside the app (under the UI scale); a size the window
 * cannot hold is brought back inside it when read.
 */

/** The state a modal reopens in. `width` / `height` absent: its opening size. */
export interface ModalFrameState {
  width?: number;
  height?: number;
  maximised: boolean;
  /** Zoom de modale, percent. */
  zoom: number;
}

export const MODAL_FRAME_STORAGE_PREFIX = "pdo.modal.";

export const MIN_MODAL_ZOOM = 50;
export const MAX_MODAL_ZOOM = 200;
export const MODAL_ZOOM_STEP = 10;
export const DEFAULT_MODAL_ZOOM = 100;

/** The smallest size a resize leaves a modal at, CSS pixels. */
export const MIN_MODAL_WIDTH = 280;
export const MIN_MODAL_HEIGHT = 160;

/** What the window keeps around a modal: 16 px each side across, 32 px each side down. */
export const MODAL_MARGIN_X = 32;
export const MODAL_MARGIN_Y = 64;

export const DEFAULT_MODAL_FRAME: ModalFrameState = { maximised: false, zoom: DEFAULT_MODAL_ZOOM };

/** A zoom between 50 and 200 %, whole percent; anything unreadable is 100. */
export function clampModalZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return DEFAULT_MODAL_ZOOM;
  return Math.min(MAX_MODAL_ZOOM, Math.max(MIN_MODAL_ZOOM, Math.round(zoom)));
}

/**
 * One step of the Zoom de modale: to the next multiple of 10 up (`dir` 1) or
 * down (-1), so 75 goes to 80 or 70; bounded to 50–200.
 */
export function stepModalZoom(zoom: number, dir: 1 | -1): number {
  const z = clampModalZoom(zoom);
  const next = dir > 0 ? Math.floor(z / MODAL_ZOOM_STEP) * MODAL_ZOOM_STEP + MODAL_ZOOM_STEP : Math.ceil(z / MODAL_ZOOM_STEP) * MODAL_ZOOM_STEP - MODAL_ZOOM_STEP;
  return clampModalZoom(next);
}

/** The largest size the window holds, CSS pixels. */
export function modalBounds(viewport: { width: number; height: number }): { width: number; height: number } {
  return {
    width: Math.max(MIN_MODAL_WIDTH, viewport.width - MODAL_MARGIN_X),
    height: Math.max(MIN_MODAL_HEIGHT, viewport.height - MODAL_MARGIN_Y),
  };
}

function clampLength(v: unknown, min: number, max: number): number | undefined {
  if (typeof v !== "number" || !Number.isFinite(v) || v <= 0) return undefined;
  return Math.round(Math.min(max, Math.max(min, v)));
}

/** `state` made sound: zoom in 50–200, a size between the minimum and the window. */
export function clampModalFrame(state: Partial<ModalFrameState> | null | undefined, viewport: { width: number; height: number }): ModalFrameState {
  const bounds = modalBounds(viewport);
  const out: ModalFrameState = {
    maximised: state?.maximised === true,
    zoom: typeof state?.zoom === "number" ? clampModalZoom(state.zoom) : DEFAULT_MODAL_ZOOM,
  };
  const width = clampLength(state?.width, MIN_MODAL_WIDTH, bounds.width);
  const height = clampLength(state?.height, MIN_MODAL_HEIGHT, bounds.height);
  if (width !== undefined) out.width = width;
  if (height !== undefined) out.height = height;
  return out;
}

/** What `localStorage` offers, for a test to hand its own. */
export type FrameStorage = Pick<Storage, "getItem" | "setItem">;

function defaultStorage(): FrameStorage | undefined {
  try {
    return typeof localStorage === "undefined" ? undefined : localStorage;
  } catch {
    return undefined;
  }
}

/** The session's copy, for a store that refused a write. */
const session = new Map<string, ModalFrameState>();

/** Forget the session's copies (tests). */
export function resetModalFrameMemory(): void {
  session.clear();
}

/**
 * The remembered state of the modal `key`, brought inside `viewport` (CSS
 * pixels). No key, nothing stored, a corrupt value, an unreadable store:
 * the defaults.
 */
export function readModalFrame(
  key: string | undefined,
  viewport: { width: number; height: number },
  storage: FrameStorage | undefined = defaultStorage(),
): ModalFrameState {
  if (!key) return { ...DEFAULT_MODAL_FRAME };
  let stored: unknown;
  try {
    const raw = storage?.getItem(MODAL_FRAME_STORAGE_PREFIX + key);
    stored = raw ? JSON.parse(raw) : undefined;
  } catch {
    stored = undefined;
  }
  if (stored === undefined) stored = session.get(key);
  if (!stored || typeof stored !== "object") return { ...DEFAULT_MODAL_FRAME };
  return clampModalFrame(stored as Partial<ModalFrameState>, viewport);
}

/** Remember `state` for the modal `key`; no key: nothing. Never throws. */
export function writeModalFrame(key: string | undefined, state: ModalFrameState, storage: FrameStorage | undefined = defaultStorage()): void {
  if (!key) return;
  const kept: ModalFrameState = { maximised: state.maximised, zoom: clampModalZoom(state.zoom) };
  if (state.width !== undefined) kept.width = Math.round(state.width);
  if (state.height !== undefined) kept.height = Math.round(state.height);
  session.set(key, kept);
  try {
    storage?.setItem(MODAL_FRAME_STORAGE_PREFIX + key, JSON.stringify(kept));
  } catch {
    // quota / disabled / private mode → the session's copy only
  }
}
