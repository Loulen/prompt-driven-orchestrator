/**
 * The cadre de modale (CORE-273, ADR draft « les modales se redimensionnent
 * et zooment »): the three gestures every modal carries, in one module of
 * the kit. The kit's `Modal` wears it; any other dialog can (the artifact
 * modal, the overlay dialog of New Run, a bespoke `role="dialog"`):
 *
 * ```tsx
 * const ref = useRef<HTMLDialogElement>(null);
 * const frame = useModalFrame(ref, { size: "l", frameKey: "artifact" });
 * <dialog
 *   ref={ref}
 *   {...frame.rootProps}
 *   className={cx("my-dialog", frame.rootProps.className)}
 *   style={{ ...myStyle, ...frame.rootProps.style }}
 * >
 *   <header {...frame.headProps}>… title … {frame.controls} <CloseButton /></header>
 *   <div className="my-body" style={frame.bodyStyle}>…</div>
 *   <footer>…</footer>
 *   {frame.handles}
 * </dialog>
 * ```
 *
 * - **Resize**: a grip on each edge and corner (`handles`); the modal stays
 *   centred, so the opposite edge moves by the same amount; bounded by the
 *   window minus a margin and by a usable minimum. A double-click on a grip
 *   gives back the opening size. The root must be positioned (a native modal
 *   `<dialog>` is; a `div` gets `position: relative` from `.d-framed`).
 * - **Modale agrandie**: the Expand button (`controls`) or a double-click on
 *   the title bar (`headProps`, buttons and fields ignored) fills the window
 *   with a 16 px margin and hides the grips; again, the previous size.
 * - **Zoom de modale**: `bodyStyle` zooms the body only, 50–200 %, multiplied
 *   by the UI scale. − % + inline when the modal is at least 600 px wide, a
 *   `%` chip opening a popover below; Ctrl+wheel over the modal, Ctrl+= / − /
 *   0 while the focus is in it (the browser's zoom keeps working elsewhere).
 *
 * Size, agrandie and zoom are remembered per `frameKey` and per browser
 * (`modalFrameMemory.ts`); no key, not remembered. `gestures: false` gives
 * an empty frame: no grip, no control, no zoom.
 * The Agrandir shortcut toggles the same agrandie as Expand (`frameSurface.ts`).
 *
 * Merge `rootProps.className` and `rootProps.style` with the dialog's own: a
 * spread alone would drop them. A dialog nested in another framed one keeps
 * its shortcuts to itself.
 */
import * as React from "react";
import { Maximize2, Minimize2 } from "lucide-react";
import { IconButton } from "./controls";
import { ModalZoomControl } from "./modalZoom";
import { cx } from "./util";
import { appZoom, cssViewport } from "../zoom";
import { shortcutKbd } from "../../lib/shortcuts";
import type { TargetSurface } from "../../lib/foreground";
import { useFrameSurface } from "./frameSurface";
import { useWindowUnderToasts } from "../toastClearance";
import {
  DEFAULT_MODAL_FRAME,
  DEFAULT_MODAL_ZOOM,
  MIN_MODAL_HEIGHT,
  MIN_MODAL_WIDTH,
  clampModalZoom,
  modalBounds,
  readModalFrame,
  stepModalZoom,
  writeModalFrame,
  type ModalFrameState,
} from "./modalFrameMemory";

/** The opening size: `s` 380, `m` 500, `l` the reading width, min(1280px, 85vw). */
export type ModalFrameSize = "s" | "m" | "l";

export interface ModalFrameOptions {
  /** The opening size, for the zoom control's form before the modal is measured. Default `m`. */
  size?: ModalFrameSize;
  /** The kind of modal, for the memory: same key, same size, agrandie and zoom. None: not remembered. */
  frameKey?: string;
  /** false: no grip, no control, no zoom, no shortcut. Default true. */
  gestures?: boolean;
  /** A separator closes `controls`, before the close button. Default true. */
  separator?: boolean;
  /** What the Agrandir shortcut aims at first, when there is one (the artifact modal's first visible diagram). */
  preferred?: () => TargetSurface | null;
}

export interface ModalFrame {
  /** Whether the gestures are on. */
  enabled: boolean;
  /** The live state: size (absent: opening size), agrandie, zoom. */
  state: ModalFrameState;
  /** On the dialog's root, its own class names merged into `className`. */
  rootProps: {
    className?: string;
    style?: React.CSSProperties;
    "data-frame-h"?: "";
    "data-maximised"?: "";
  };
  /** On the title bar: the double-click that toggles agrandie. */
  headProps: { onDoubleClick?: (e: React.MouseEvent<HTMLElement>) => void };
  /** On the body: its Zoom de modale. */
  bodyStyle?: React.CSSProperties;
  /** The Zoom de modale and Expand, then a separator: before the close button. */
  controls: React.ReactNode;
  /** The grips and the size readout: last children of the root. */
  handles: React.ReactNode;
  /** Toggle agrandie (a caller's own gesture). */
  toggleMaximised: () => void;
  /** Set the Zoom de modale, percent. */
  setZoom: (zoom: number) => void;
}

/** From this width (CSS px) the zoom control is inline, − % +; below, a `%` chip and a popover. */
const INLINE_ZOOM_MIN_WIDTH = 600;

/** The opening widths, for the zoom control's form before the modal is measured. */
const OPENING_WIDTH: Record<ModalFrameSize, number> = { s: 380, m: 500, l: 1280 };

type Grip = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";
const GRIPS: readonly Grip[] = ["n", "s", "e", "w", "ne", "nw", "se", "sw"];
const CURSOR: Record<Grip, string> = {
  n: "ns-resize",
  s: "ns-resize",
  e: "ew-resize",
  w: "ew-resize",
  ne: "nesw-resize",
  sw: "nesw-resize",
  nw: "nwse-resize",
  se: "nwse-resize",
};

/** Whether a grip changes the width (`across`) and the height (`down`). */
const across = (g: Grip) => g !== "n" && g !== "s";
const down = (g: Grip) => g !== "e" && g !== "w";

/** What Ctrl+wheel needs to turn by one step: a mouse notch is about 100, a trackpad pinch many small deltas. */
const WHEEL_STEP = 50;

/** A double-click on these is theirs, not the title bar's. */
const OWN_DOUBLE_CLICK = 'button, a, input, select, textarea, [role="button"], [role="radio"], [contenteditable="true"], .d-anchor';

interface Drag {
  grip: Grip;
  x: number;
  y: number;
  zoom: number;
  width: number;
  height: number;
}

/** Force the grip's cursor on the whole page, and no text selection, while a resize runs. */
function holdPage(grip: Grip | null): void {
  const html = document.documentElement;
  if (grip) {
    html.style.setProperty("--d-resize-cursor", CURSOR[grip]);
    html.setAttribute("data-d-resizing", "");
  } else {
    html.style.removeProperty("--d-resize-cursor");
    html.removeAttribute("data-d-resizing");
  }
}

/** The cadre de modale of the dialog `ref` points at. See the module's comment. */
export function useModalFrame<E extends HTMLElement>(ref: React.RefObject<E | null>, options: ModalFrameOptions = {}): ModalFrame {
  const { size = "m", frameKey, gestures = true, separator = true, preferred } = options;
  const enabled = gestures;
  const [state, setState] = React.useState<ModalFrameState>(() =>
    enabled ? readModalFrame(frameKey, cssViewport()) : { ...DEFAULT_MODAL_FRAME },
  );
  // The live size while a grip is pulled; committed on release.
  const [live, setLive] = React.useState<{ width: number; height: number; grip: Grip } | null>(null);
  const [measured, setMeasured] = React.useState<number | null>(null);
  const drag = React.useRef<Drag | null>(null);
  const key = React.useRef(frameKey);
  React.useLayoutEffect(() => {
    key.current = frameKey;
  });
  // Another kind of modal in the same dialog: its own memory.
  const [readKey, setReadKey] = React.useState(frameKey);
  if (readKey !== frameKey) {
    setReadKey(frameKey);
    setState(enabled ? readModalFrame(frameKey, cssViewport()) : { ...DEFAULT_MODAL_FRAME });
  }

  const commit = React.useCallback((next: (s: ModalFrameState) => ModalFrameState) => {
    setState((prev) => {
      const out = next(prev);
      if (out !== prev) writeModalFrame(key.current, out);
      return out;
    });
  }, []);

  const setZoom = React.useCallback(
    (zoom: number) =>
      commit((s) => {
        const z = clampModalZoom(zoom);
        return z === s.zoom ? s : { ...s, zoom: z };
      }),
    [commit],
  );
  const toggleMaximised = React.useCallback(() => commit((s) => ({ ...s, maximised: !s.maximised })), [commit]);
  useFrameSurface(ref, enabled, toggleMaximised, preferred);
  useWindowUnderToasts(ref);

  // Ctrl+= / − / 0 with the focus in the modal; Ctrl+wheel with the pointer over it.
  React.useEffect(() => {
    const root = ref.current;
    if (!enabled || !root) return;
    // An event from a framed dialog nested in this one is that dialog's.
    const ours = (e: Event) => !(e.target instanceof Element) || e.target.closest(".d-framed") === root;
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || !ours(e)) return;
      const dir =
        e.key === "=" || e.key === "+" || e.code === "NumpadAdd"
          ? 1
          : e.key === "-" || e.key === "_" || e.code === "NumpadSubtract"
            ? -1
            : e.key === "0" || e.code === "Numpad0"
              ? 0
              : null;
      if (dir === null) return;
      e.preventDefault();
      commit((s) => {
        const z = dir === 0 ? DEFAULT_MODAL_ZOOM : stepModalZoom(s.zoom, dir);
        return z === s.zoom ? s : { ...s, zoom: z };
      });
    };
    let turned = 0;
    const onWheel = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey) || !ours(e)) return;
      if (e.target === root) {
        // The root itself is also its backdrop (a native modal `<dialog>`): over the box only.
        const r = root.getBoundingClientRect();
        if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) return;
      }
      e.preventDefault();
      if (Math.sign(e.deltaY) !== Math.sign(turned)) turned = 0;
      turned += e.deltaY;
      if (Math.abs(turned) < WHEEL_STEP) return;
      const dir = turned < 0 ? 1 : -1;
      turned = 0;
      commit((s) => {
        const z = stepModalZoom(s.zoom, dir);
        return z === s.zoom ? s : { ...s, zoom: z };
      });
    };
    root.addEventListener("keydown", onKey);
    root.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      root.removeEventListener("keydown", onKey);
      root.removeEventListener("wheel", onWheel);
    };
  }, [enabled, ref, commit]);

  // The modal's width, for the zoom control's form.
  React.useEffect(() => {
    const root = ref.current;
    if (!enabled || !root || typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(() => {
      const w = root.getBoundingClientRect().width / appZoom(root);
      if (w > 0) setMeasured(w);
    });
    watch.observe(root);
    return () => watch.disconnect();
  }, [enabled, ref]);

  // A resize cut short (the modal unmounted mid-gesture) lets go of the page.
  React.useEffect(
    () => () => {
      if (drag.current) holdPage(null);
    },
    [],
  );

  if (!enabled) {
    return { enabled, state, rootProps: {}, headProps: {}, controls: null, handles: null, toggleMaximised, setZoom };
  }

  const startDrag = (grip: Grip) => (e: React.PointerEvent<HTMLDivElement>) => {
    const root = ref.current;
    if (!root || e.button !== 0) return;
    e.preventDefault();
    const zoom = appZoom(root);
    const r = root.getBoundingClientRect();
    drag.current = {
      grip,
      x: e.clientX,
      y: e.clientY,
      zoom,
      width: state.width ?? r.width / zoom,
      height: state.height ?? r.height / zoom,
    };
    e.currentTarget.setPointerCapture?.(e.pointerId);
    e.currentTarget.setAttribute("data-active", "");
    holdPage(grip);
    setLive({ width: Math.round(drag.current.width), height: Math.round(drag.current.height), grip });
  };
  const sizeAt = (e: React.PointerEvent): { width: number; height: number } | null => {
    const d = drag.current;
    if (!d) return null;
    const bounds = modalBounds(cssViewport());
    // Centred: the opposite edge moves too, so the size changes by twice the pointer's way.
    const sx = d.grip.includes("e") ? 1 : d.grip.includes("w") ? -1 : 0;
    const sy = d.grip.includes("s") ? 1 : d.grip.includes("n") ? -1 : 0;
    const width = sx ? d.width + (2 * sx * (e.clientX - d.x)) / d.zoom : d.width;
    const height = sy ? d.height + (2 * sy * (e.clientY - d.y)) / d.zoom : d.height;
    return {
      width: Math.round(Math.min(bounds.width, Math.max(MIN_MODAL_WIDTH, width))),
      height: Math.round(Math.min(bounds.height, Math.max(MIN_MODAL_HEIGHT, height))),
    };
  };
  const moveDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    const next = sizeAt(e);
    if (next && drag.current) setLive({ ...next, grip: drag.current.grip });
  };
  // Released: the size is kept. Cancelled, or the capture lost (a switch of
  // window, a context menu): the size before the gesture.
  const endDrag = (keep: boolean) => (e: React.PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    const next = keep ? sizeAt(e) : null;
    if (!d) return;
    drag.current = null;
    e.currentTarget.removeAttribute("data-active");
    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    holdPage(null);
    setLive(null);
    if (!next) return;
    commit((s) => ({ ...s, width: across(d.grip) ? next.width : s.width, height: down(d.grip) ? next.height : s.height }));
  };
  const reset = () =>
    commit((s) => (s.width === undefined && s.height === undefined ? s : { maximised: s.maximised, zoom: s.zoom }));

  // Only the dimensions the grip pulls are written: the other one keeps its own rule.
  const width = live && across(live.grip) ? live.width : state.width;
  const height = live && down(live.grip) ? live.height : state.height;
  const maximised = state.maximised;
  const shownWidth = maximised ? Infinity : (measured ?? width ?? OPENING_WIDTH[size]);
  const inline = shownWidth >= INLINE_ZOOM_MIN_WIDTH;

  const rootProps: ModalFrame["rootProps"] = {
    className: cx("d-framed", `d-framed--${size}`, maximised && "d-framed--max"),
    style: maximised ? undefined : { width: width !== undefined ? `${width}px` : undefined, height: height !== undefined ? `${height}px` : undefined },
    "data-frame-h": !maximised && height !== undefined ? "" : undefined,
    "data-maximised": maximised ? "" : undefined,
  };

  const controls = (
    <>
      <ModalZoomControl zoom={state.zoom} inline={inline} onChange={setZoom} />
      <IconButton
        icon={maximised ? Minimize2 : Maximize2}
        label="Expand"
        kbd={shortcutKbd("agrandir")}
        pressed={maximised}
        description={maximised ? "Click again, or double-click the title bar, for the previous size" : "Or double-click the title bar"}
        data-testid="modal-expand"
        onClick={toggleMaximised}
      />
      {separator && <span className="d-frame__sep" aria-hidden />}
    </>
  );

  const handles = maximised ? null : (
    <>
      {GRIPS.map((g) => (
        <div
          key={g}
          aria-hidden
          data-grip={g}
          className={`d-framed__grip d-framed__grip--${g}`}
          onPointerDown={startDrag(g)}
          onPointerMove={moveDrag}
          onPointerUp={endDrag(true)}
          onPointerCancel={endDrag(false)}
          onLostPointerCapture={endDrag(false)}
          onDoubleClick={reset}
        />
      ))}
      {live && (
        <div className="d-framed__size" data-testid="modal-size" aria-hidden>
          {live.width} × {live.height}
        </div>
      )}
    </>
  );

  return {
    enabled,
    state,
    rootProps,
    headProps: {
      onDoubleClick: (e) => {
        if (e.target instanceof Element && e.target.closest(OWN_DOUBLE_CLICK)) return;
        toggleMaximised();
      },
    },
    bodyStyle: state.zoom === DEFAULT_MODAL_ZOOM ? undefined : { zoom: state.zoom / 100 },
    controls,
    handles,
    toggleMaximised,
    setZoom,
  };
}
