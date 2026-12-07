import type { ReactNode } from "react";
import { PanelLeftClose, PanelLeftOpen, PanelRightClose, PanelRightOpen } from "lucide-react";
import { IconButton } from "./kit";

/**
 * What a collapsed side panel leaves (CORE-481, « rail »): a narrow strip with
 * the button that reopens it, its name written vertically (a click reopens it
 * too) and, under it, a status the panel wants to keep in sight. Styles in
 * `app/shell.css` (`sh-rail`).
 */
export function PanelRail({
  side,
  label,
  expandLabel,
  kbd,
  onExpand,
  testId,
  children,
}: {
  side: "left" | "right";
  /** The panel's name, written along the rail. */
  label: string;
  /** The accessible name of the reopen button. */
  expandLabel: string;
  kbd?: string;
  onExpand: () => void;
  testId: string;
  children?: ReactNode;
}) {
  return (
    <div className="sh-rail" data-side={side} data-testid={testId}>
      <IconButton
        icon={side === "left" ? PanelLeftOpen : PanelRightOpen}
        label={expandLabel}
        kbd={kbd}
        onClick={onExpand}
        data-testid={`${testId}-expand`}
      />
      <button type="button" className="sh-rail__label" tabIndex={-1} title={expandLabel} onClick={onExpand}>
        {label}
      </button>
      {children && <div className="sh-rail__status">{children}</div>}
    </div>
  );
}

/** The button, in a panel's header, that collapses it to its rail. */
export function CollapseButton({
  side,
  label,
  kbd,
  onCollapse,
  testId,
  size,
}: {
  side: "left" | "right";
  label: string;
  kbd?: string;
  onCollapse: () => void;
  testId: string;
  size?: "sm" | "md";
}) {
  return (
    <IconButton
      icon={side === "left" ? PanelLeftClose : PanelRightClose}
      label={label}
      kbd={kbd}
      size={size}
      onClick={onCollapse}
      className="sh-collapse"
      data-testid={testId}
    />
  );
}
