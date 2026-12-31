import { useEffect, useLayoutEffect, useRef, type ClipboardEvent, type ReactNode } from "react";
import { X } from "lucide-react";
import { IconButton } from "./kit";
import { FOCUSABLE } from "./kit/layer";
import { keepTabInside } from "./kit/focusTrap";
import { markFocusGivenBack } from "./kit/focusGivenBack";
import { useModalFrame } from "./kit/modalFrame";
import { cx } from "./kit/util";
import { appRoot } from "./zoom";

/** Whether `el` is drawn, thus can hold the focus. jsdom has no `checkVisibility`. */
const shown = (el: HTMLElement) => typeof el.checkVisibility !== "function" || el.checkVisibility();

/**
 * The kit's dialog frame (a 32 px title bar, the body, a 40 px footer) in a
 * fixed overlay rather than a native modal `<dialog>`: for a form that other
 * surfaces open over while it stays mounted (Settings from New Run, #691; a
 * guided tour aiming into it), which the top layer of a modal dialog would
 * cover. Mount it to open it. The focus goes to the control marked
 * `data-autofocus` (else the body's first control), Tab keeps it inside, and it comes back to the opener; Escape (unless a layer
 * inside took it) and a click on the backdrop close it; Ctrl+Enter submits.
 * When a menu or a panel of the form closes with the focus in it, the focus goes
 * back to the control it was opened from.
 * It wears the cadre de modale (CORE-418): resize, Expand, the Zoom de modale
 * of its body, remembered under `frameKey` (default `testId`).
 */
export default function OverlayDialog({
  title,
  headerExtra,
  footerNote,
  alert,
  actions,
  children,
  onClose,
  onSubmit,
  onPaste,
  size = "l",
  className,
  testId,
  frameKey,
}: {
  title: string;
  /** Controls in the title bar, after the title (a mode switch). */
  headerExtra?: ReactNode;
  footerNote?: ReactNode;
  /** What failed at the submit, right above the footer, outside the scrolling
   *  body: seen whole without scrolling, next to the button that caused it. */
  alert?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  onClose: () => void;
  onSubmit?: () => void;
  onPaste?: (e: ClipboardEvent) => void;
  size?: "m" | "l";
  className?: string;
  testId?: string;
  /** The kind of modal, for the cadre de modale's memory. Default `testId`; neither: none. */
  frameKey?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const frame = useModalFrame(ref, { size, frameKey: frameKey ?? testId });
  const close = useRef(onClose);
  const submit = useRef(onSubmit);
  /** The last element focused in the box. */
  const lastInside = useRef<HTMLElement | null>(null);
  /** The last element focused in the box or in a layer opened from it. */
  const lastOwned = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    close.current = onClose;
    submit.current = onSubmit;
  });
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    const d = ref.current;
    if (!d) return;
    // A disabled autofocus target (the Run name while auto-named) takes no
    // focus: the body's first control does, so typing never lands on the opener.
    const focusFirst = () =>
      (
        d.querySelector<HTMLElement>("[data-autofocus]:not(:disabled)") ??
        d.querySelector<HTMLElement>(`.d-frame__body :is(${FOCUSABLE})`) ??
        d
      ).focus({ preventScroll: true });
    focusFirst();
    // To the control last focused in the box, else (gone, disabled, hidden) to the first one.
    const giveBack = () => {
      const back = lastInside.current;
      if (back?.isConnected && !back.matches(":disabled")) {
        markFocusGivenBack(back);
        back.focus({ preventScroll: true });
        if (document.activeElement === back) return;
      }
      focusFirst();
    };
    // The form settles after the opening (a mode swaps a section, a setting
    // disables the focused control), and a layer opened from it closes with the
    // focus: a focus dropped to the page comes back, else Tab, Escape and
    // Ctrl+Enter would miss the dialog. Dropped, not left: the control that held
    // it is gone. A field that changes the form as it is left (the repository's
    // short path) runs this between its focusout and the next focusin, the focus
    // on the page for that instant: taking it back would undo the Tab or the click.
    const lost = () => {
      const a = document.activeElement;
      const held = lastOwned.current;
      if (a && a !== document.body && !(d.contains(a) && a.matches(":disabled"))) return;
      if (held && (!held.isConnected || held.matches(":disabled") || !shown(held))) giveBack();
    };
    const watch = new MutationObserver(lost);
    watch.observe(d, { subtree: true, childList: true, attributes: true, attributeFilter: ["disabled"] });
    // A layer opened from the form is drawn in the app's root, out of that watch.
    // A focus lost by someone else's layer is not the dialog's: `lastOwned` stands.
    const layers = new MutationObserver(lost);
    layers.observe(appRoot() ?? document.body, { childList: true });
    return () => {
      watch.disconnect();
      layers.disconnect();
      markFocusGivenBack(opener);
      opener?.focus?.({ preventScroll: true });
    };
  }, []);
  return (
    <div
      className="ln-scrim"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close.current();
      }}
      onPaste={onPaste}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
        {...frame.rootProps}
        className={cx("d-dlg", `d-dlg--${size}`, "ln-dlg", className, frame.rootProps.className)}
        data-testid={testId}
        // React bubbles a focus through portals: one in a layer opened from the form comes here too.
        onFocus={(e) => {
          lastOwned.current = e.target;
          if (e.currentTarget.contains(e.target)) lastInside.current = e.target;
        }}
        onKeyDown={(e) => {
          // Tab stays in the dialog: past the last control, back to the first.
          if (e.key === "Tab" && ref.current) {
            keepTabInside(e, ref.current);
            return;
          }
          if (e.key === "Escape" && !e.defaultPrevented) {
            e.preventDefault();
            e.stopPropagation();
            close.current();
            return;
          }
          // Not with Shift: Ctrl+Shift+Enter is the Agrandir shortcut (CORE-425).
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !e.shiftKey && submit.current) {
            e.preventDefault();
            submit.current();
          }
        }}
      >
        <div className="d-frame">
          <header className="d-frame__head" {...frame.headProps}>
            <h2 className="d-frame__title" title={title}>
              {title}
            </h2>
            {headerExtra}
            <span className="d-grow" />
            {frame.controls}
            <IconButton icon={X} label="Close" kbd="Esc" onClick={() => close.current()} />
          </header>
          <div className="d-frame__body" style={frame.bodyStyle}>
            {children}
          </div>
          {alert && <div className="d-frame__alert">{alert}</div>}
          {(actions || footerNote) && (
            <footer className="d-frame__foot">
              <span className="d-frame__note">{footerNote}</span>
              <div className="d-frame__actions">{actions}</div>
            </footer>
          )}
        </div>
        {frame.handles}
      </div>
    </div>
  );
}
