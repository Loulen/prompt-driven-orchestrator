import type { MouseEvent, ReactNode } from "react";
import { LoaderCircle } from "lucide-react";
import { IconButton, type Icon } from "../kit";
import { keepRowKeys } from "./rowKeys";

/**
 * The hover actions of a row of the left panel: a floating bar over the end
 * of the row, shown on hover and on keyboard focus, so the row's lines never
 * move. A Run's name is cut earlier while it shows (`leftList.css`, which
 * counts on two buttons at most). Its last entry is the row's « ⋯ » menu.
 */
export default function HoverBar({ children, testId }: { children: ReactNode; testId?: string }) {
  return (
    <span className="lp-hover" data-testid={testId}>
      {children}
    </span>
  );
}

/** The icon of an action under way. */
const Waiting: Icon = (props) => <LoaderCircle {...props} className="d-spin" />;

/**
 * One icon of a `HoverBar`: its name in a tooltip; the click and the keys of
 * the row stay off the row (`keepRowKeys`).
 * `busy`: what it started is under way, a spinner in its place, inert.
 */
export function RowAction({
  icon,
  label,
  onClick,
  danger,
  testId,
  disabledReason,
  busy = false,
}: {
  icon: Icon;
  label: string;
  onClick: (e: MouseEvent<HTMLButtonElement>) => void;
  danger?: boolean;
  testId?: string;
  /** Why the caller may not make it (CORE-205): greyed, its tooltip says why. */
  disabledReason?: string;
  busy?: boolean;
}) {
  return (
    <IconButton
      icon={busy ? Waiting : icon}
      label={label}
      size="sm"
      tone={danger ? "danger" : undefined}
      data-testid={testId}
      disabledReason={busy ? undefined : disabledReason}
      aria-busy={busy || undefined}
      aria-disabled={busy || undefined}
      onClick={(e) => {
        e.stopPropagation();
        if (!busy) onClick(e);
      }}
      onKeyDown={keepRowKeys}
    />
  );
}
