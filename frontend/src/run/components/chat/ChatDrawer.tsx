import { useEffect, type MouseEvent, type ReactNode } from "react";
import { X } from "lucide-react";
import { IconButton } from "../../../shared/ui/kit";

/**
 * A full-screen drawer of the Mode Chat on a phone (design « tiroirs plein
 * écran », CORE-465): the zone covers the header, has a title and a close
 * cross, and closes on Escape. On a wide screen the same element is the
 * zone's side column and its bar is hidden (`chatMode.css`); collapsed
 * (CORE-481), the column leaves its `rail` alone.
 */
export default function ChatDrawer({
  className,
  testId,
  label,
  open,
  onClose,
  onClick,
  collapsed = false,
  rail,
  children,
}: {
  className: string;
  testId: string;
  /** The title in the drawer's bar, and its accessible name. */
  label: string;
  open: boolean;
  onClose: () => void;
  onClick?: (e: MouseEvent<HTMLElement>) => void;
  /** On a wide screen, the column is collapsed to its rail. */
  collapsed?: boolean;
  /** What the collapsed column shows (`PanelRail`). */
  rail?: ReactNode;
  children: ReactNode;
}) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);
  return (
    <aside
      className={`${className} chat-drawer`}
      data-testid={testId}
      data-open={open ? "" : undefined}
      data-collapsed={collapsed ? "" : undefined}
      aria-label={label}
      onClick={onClick}
    >
      {collapsed && rail}
      <div className="chat-drawer__bar">
        <span className="chat-drawer__title">{label}</span>
        <IconButton icon={X} label={`Close ${label}`} onClick={onClose} data-testid={`${testId}-close`} />
      </div>
      <div className="chat-drawer__body">{children}</div>
    </aside>
  );
}
