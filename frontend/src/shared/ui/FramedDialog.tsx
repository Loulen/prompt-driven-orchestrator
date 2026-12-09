import * as React from "react";
import { X } from "lucide-react";
import { IconButton } from "./kit/controls";
import { cx } from "./kit/util";
import { useModalFrame, type ModalFrameSize } from "./kit/modalFrame";

export interface FramedDialogProps extends Omit<React.HTMLAttributes<HTMLDivElement>, "title"> {
  /** The opening size: `s` 380, `m` 500 (confirmations), `l` the reading width, min(1280px, 85vw). */
  size: ModalFrameSize;
  /** The kind of modal, for the memory of its size, agrandie and zoom (CORE-273). */
  frameKey: string;
  title: React.ReactNode;
  /** The title's id, for an `aria-labelledby` on the dialog. */
  titleId?: string;
  /** The title's tooltip, when `title` is an element. */
  titleText?: string;
  icon?: React.ReactNode;
  /** In the title bar, after the title (a path, an Up button). */
  headExtra?: React.ReactNode;
  /** The close control (✕), absent without it. */
  onClose?: () => void;
  /** The close control's accessible name. Default « Close ». */
  closeLabel?: string;
  /** The close control does nothing yet: greyed, this sentence in its tooltip. */
  closeDisabledReason?: string;
  /** Left of the footer: a meta line. */
  footerNote?: React.ReactNode;
  /** Right of the footer: the buttons, the primary last. */
  actions?: React.ReactNode;
  bodyClassName?: string;
  bodyTestId?: string;
  /** Before the frame, inside the box (a drop overlay). */
  overlay?: React.ReactNode;
  /** The box's own ref (focus, a trap): the frame uses it too. */
  boxRef?: React.RefObject<HTMLDivElement | null>;
}

/**
 * A core dialog drawn in the kit's modal (`d-dlg`, `d-frame`) and wearing the
 * cadre de modale (`useModalFrame`): grips, Expand, Zoom de modale, remembered
 * per `frameKey`. Only the box: the caller keeps its own backdrop, Escape,
 * focus and close guard, so a bespoke `role="dialog"` moves onto the frame
 * without changing how it opens or closes (CORE-419).
 */
export default function FramedDialog({
  size,
  frameKey,
  title,
  titleId,
  titleText,
  icon,
  headExtra,
  onClose,
  closeLabel = "Close",
  closeDisabledReason,
  footerNote,
  actions,
  bodyClassName,
  bodyTestId,
  overlay,
  boxRef,
  className,
  style,
  children,
  ...rest
}: FramedDialogProps) {
  const own = React.useRef<HTMLDivElement>(null);
  const ref = boxRef ?? own;
  const frame = useModalFrame(ref, { size, frameKey, separator: Boolean(onClose) });
  const tip = titleText ?? (typeof title === "string" ? title : undefined);
  return (
    <div
      ref={ref}
      {...rest}
      {...frame.rootProps}
      className={cx("d-dlg", `d-dlg--${size}`, className, frame.rootProps.className)}
      style={{ ...style, ...frame.rootProps.style }}
    >
      {overlay}
      <div className="d-frame">
        <header className="d-frame__head" {...frame.headProps}>
          {icon}
          <h2 id={titleId} className="d-frame__title" title={tip}>
            {title}
          </h2>
          {headExtra}
          <span className="d-grow" />
          {frame.controls}
          {onClose && (
            <IconButton icon={X} label={closeLabel} kbd="Esc" disabledReason={closeDisabledReason} onClick={onClose} />
          )}
        </header>
        <div className={cx("d-frame__body", bodyClassName)} style={frame.bodyStyle} data-testid={bodyTestId}>
          {children}
        </div>
        {(actions || footerNote) && (
          <footer className="d-frame__foot">
            <span className="d-frame__note">{footerNote}</span>
            <div className="d-frame__actions">{actions}</div>
          </footer>
        )}
      </div>
      {frame.handles}
    </div>
  );
}
