import { useRef, type KeyboardEvent, type RefObject } from "react";
import { cn } from "@/shared/lib/utils";

/**
 * The inline rename of a row of the left panel, in place of its name. Enter
 * commits and Escape cancels: the row takes the focus back, so that the
 * keyboard goes on from it. A click elsewhere commits too, and keeps the focus
 * where the person clicked.
 */
export default function RenameField({
  value,
  onChange,
  onCommit,
  onCancel,
  mono = false,
  autoFocus = false,
  inputRef,
  testId,
}: {
  value: string;
  onChange: (value: string) => void;
  onCommit: () => void;
  onCancel: () => void;
  /** The name is written in the code font. */
  mono?: boolean;
  autoFocus?: boolean;
  inputRef?: RefObject<HTMLInputElement | null>;
  testId: string;
}) {
  const leaving = useRef(false);
  function end(event: KeyboardEvent<HTMLInputElement>, how: () => void) {
    const row = event.currentTarget.closest<HTMLElement>(".lp-row");
    // The blur this makes is no click elsewhere: it must not commit.
    leaving.current = true;
    row?.focus({ preventScroll: true });
    leaving.current = false;
    how();
  }
  return (
    <input
      ref={inputRef}
      autoFocus={autoFocus}
      className={cn("lp-rename", mono && "lp-rename--mono")}
      aria-label="Name"
      value={value}
      onChange={(e) => onChange(e.target.value)}
      onBlur={() => {
        if (!leaving.current) onCommit();
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") end(e, onCommit);
        if (e.key === "Escape") end(e, onCancel);
      }}
      onClick={(e) => e.stopPropagation()}
      data-testid={testId}
    />
  );
}
