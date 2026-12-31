/**
 * The floating layers of the kit: a tooltip or a submenu next to its anchor
 * (`Floating`), a panel under its trigger that closes itself (`AnchoredPanel`).
 *
 * Both are portalled into the anchor's open `<dialog>` (everything outside a
 * modal dialog is inert) or into the app's root, and shown in the top layer
 * (`popover="manual"`) when there is one, so they stay above modal dialogs. They are placed
 * from screen rects and written in CSS pixels (`toCss`): the app is drawn
 * with the UI scale's zoom.
 */
import * as React from "react";
import { createPortal } from "react-dom";
import { toCss } from "../zoom";

const MARGIN = 8;

export const FOCUSABLE =
  'button:not([disabled]), [href], input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])';

/** Where a floating layer of `anchor` is mounted. */
function hostOf(anchor: Element | null): HTMLElement {
  return ((anchor?.closest("dialog[open]") as HTMLElement | null) ??
    document.getElementById("root") ??
    document.body) as HTMLElement;
}

/** Whether the engine has a top layer for popovers. Without (a test, an old
 *  engine), a layer is a fixed element with a z-index. */
const TOP_LAYER = typeof HTMLElement !== "undefined" && "showPopover" in HTMLElement.prototype;
const POPOVER = TOP_LAYER ? "manual" : undefined;

/** Into the top layer, when the engine has one. */
function lift(el: HTMLElement): void {
  if (TOP_LAYER && !el.matches(":popover-open")) el.showPopover();
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, hi));

/**
 * The band of the window where `el` can be seen, top to bottom: the window
 * cut by every ancestor that clips its overflow (the scrolling body of a
 * Modal stops above its foot).
 */
function visibleBand(el: Element): { top: number; bottom: number } {
  let top = MARGIN;
  let bottom = window.innerHeight - MARGIN;
  for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
    const s = getComputedStyle(p);
    if (s.overflowY === "visible" && s.overflow === "visible") continue;
    const b = p.getBoundingClientRect();
    top = Math.max(top, b.top);
    bottom = Math.min(bottom, b.bottom);
  }
  return { top, bottom };
}

export type Side = "bottom" | "top" | "right" | "left";

/**
 * A fixed layer next to `anchor`. Flips when there is no room, stays inside
 * the window. No dismiss logic: the owner closes it.
 */
export function Floating({
  anchor,
  open,
  side = "bottom",
  align = "start",
  gap = 4,
  className,
  children,
  ...rest
}: {
  anchor: HTMLElement | null;
  open: boolean;
  side?: Side;
  align?: "start" | "center" | "end";
  gap?: number;
  className?: string;
  children: React.ReactNode;
} & Omit<React.HTMLAttributes<HTMLDivElement>, "children" | "className">) {
  const ref = React.useRef<HTMLDivElement>(null);
  React.useLayoutEffect(() => {
    const el = ref.current;
    if (!open || !el || !anchor) return;
    lift(el);
    const r = anchor.getBoundingClientRect();
    const p = el.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let top: number;
    let left: number;
    if (side === "right" || side === "left") {
      const fitsRight = r.right + gap + p.width <= vw - MARGIN;
      const fitsLeft = r.left - gap - p.width >= MARGIN;
      left = (side === "right" ? fitsRight || !fitsLeft : !fitsLeft && fitsRight) ? r.right + gap : r.left - gap - p.width;
      top = clamp(align === "center" ? r.top + r.height / 2 - p.height / 2 : r.top - 3, MARGIN, vh - p.height - MARGIN);
    } else {
      const below = vh - r.bottom - gap - MARGIN;
      const above = r.top - gap - MARGIN;
      const up = side === "top" ? p.height <= above || above > below : p.height > below && above > below;
      top = up ? r.top - gap - p.height : r.bottom + gap;
      left = align === "center" ? r.left + r.width / 2 - p.width / 2 : align === "end" ? r.right - p.width : r.left;
      left = clamp(left, MARGIN, vw - p.width - MARGIN);
      el.dataset.side = up ? "top" : "bottom";
    }
    el.style.top = `${toCss(top)}px`;
    el.style.left = `${toCss(left)}px`;
    el.style.visibility = "visible";
  });
  if (!open || !anchor) return null;
  return createPortal(
    <div ref={ref} popover={POPOVER} className={className} {...rest}>
      {children}
    </div>,
    hostOf(anchor),
  );
}

/**
 * A panel under its anchor (a dropdown, a menu, a popover). Opens where it
 * fits in the box that shows its anchor (the body of a Modal, not its foot),
 * else flips up when there is no room below; stays inside the window. Closes
 * on Escape (focus back on the anchor), on a pointer-down outside, on resize
 * and on a scroll that moves the anchor. A toast counts as inside: its action
 * (« Undo » of what the panel just did) leaves the panel open.
 */
export function AnchoredPanel({
  anchor,
  open,
  onClose,
  align = "start",
  matchWidth = true,
  className,
  children,
  ...rest
}: {
  anchor: React.RefObject<HTMLElement | null>;
  open: boolean;
  onClose: () => void;
  align?: "start" | "end";
  /** At least as wide as the anchor. */
  matchWidth?: boolean;
  className?: string;
  role?: string;
  id?: string;
  "aria-label"?: string;
  /** On the whole box, its edge included: a list of a field cancels it to keep the focus there. */
  onMouseDown?: React.MouseEventHandler<HTMLDivElement>;
  children: React.ReactNode;
}) {
  const ref = React.useRef<HTMLDivElement>(null);
  const close = React.useRef(onClose);
  /** Where the anchor was when the panel was last placed. */
  const placedAt = React.useRef<{ top: number; left: number } | null>(null);
  React.useLayoutEffect(() => {
    close.current = onClose;
  });

  // Placed on every render while open: the content changes the height.
  React.useLayoutEffect(() => {
    const el = ref.current;
    const a = anchor.current;
    if (!open || !el || !a) return;
    lift(el);
    const r = a.getBoundingClientRect();
    placedAt.current = { top: r.top, left: r.left };
    el.style.maxHeight = "";
    el.style.minWidth = matchWidth ? `${toCss(r.width)}px` : "";
    const p = el.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const below = vh - r.bottom - 2 - MARGIN;
    const above = r.top - 2 - MARGIN;
    const band = visibleBand(a);
    const up =
      p.height <= band.bottom - r.bottom - 2
        ? false
        : p.height <= r.top - 2 - band.top || (p.height > below && above > below);
    const room = up ? above : below;
    const h = Math.min(p.height, room);
    const top = up ? r.top - 2 - h : r.bottom + 2;
    const left = clamp(align === "end" ? r.right - p.width : r.left, MARGIN, vw - p.width - MARGIN);
    el.style.top = `${toCss(top)}px`;
    el.style.left = `${toCss(left)}px`;
    if (p.height > room) el.style.maxHeight = `${toCss(room)}px`;
    el.dataset.side = up ? "top" : "bottom";
    el.style.visibility = "visible";
  });

  React.useEffect(() => {
    if (!open) return;
    // A pointer-down in another open panel, or in a menu, is one nested in
    // this one; one in the toasts acts on what the panel did.
    const inside = (t: EventTarget | null) =>
      t instanceof Element &&
      (!!ref.current?.contains(t) ||
        !!anchor.current?.contains(t) ||
        !!t.closest('.d-pop, [data-slot="dropdown-menu-content"], .d-toasts'));
    const topmost = () => {
      const all = document.querySelectorAll(".d-pop");
      return all[all.length - 1] === ref.current;
    };
    const onDown = (e: PointerEvent) => {
      if (!inside(e.target)) close.current();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !topmost()) return;
      e.preventDefault();
      e.stopPropagation();
      close.current();
      (anchor.current?.matches(FOCUSABLE) ? anchor.current : anchor.current?.querySelector<HTMLElement>(FOCUSABLE))?.focus({
        preventScroll: true,
      });
    };
    // Only a scroll that moves the anchor: a box beside it (a list that
    // shrinks under a choice made in the panel) leaves the panel in place, and
    // so does the scroll that brought the anchor into view just before the
    // click that opened it, delivered at the next frame, once the panel is open.
    const onScroll = (e: Event) => {
      const t = e.target;
      if (t instanceof Node && ref.current?.contains(t)) return;
      if (t instanceof Element && anchor.current && !t.contains(anchor.current)) return;
      const r = anchor.current?.getBoundingClientRect();
      const at = placedAt.current;
      if (r && at && Math.abs(r.top - at.top) < 1 && Math.abs(r.left - at.left) < 1) return;
      close.current();
    };
    const onResize = () => close.current();
    document.addEventListener("pointerdown", onDown, true);
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);
    return () => {
      document.removeEventListener("pointerdown", onDown, true);
      document.removeEventListener("keydown", onKey, true);
      document.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onResize);
    };
  }, [open, anchor]);

  if (!open || !anchor.current) return null;
  return createPortal(
    <div ref={ref} popover={POPOVER} className={["d-pop", className].filter(Boolean).join(" ")} {...rest}>
      {children}
    </div>,
    hostOf(anchor.current),
  );
}
