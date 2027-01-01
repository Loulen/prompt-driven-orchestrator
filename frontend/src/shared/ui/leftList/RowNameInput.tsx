import { useRef, type Ref } from "react";
import { cx } from "../kit/util";
import { giveFocusBack } from "../kit/focusGivenBack";

/**
 * The name of a list row while it is renamed. Enter and a blur commit, Escape
 * cancels. Enter and Escape hand the focus to the row before the input leaves,
 * else it falls to the page and the keys of the row and of the list (F2, the
 * arrows, Delete) stop answering. A blur leaves the focus where the user put it.
 */
export default function RowNameInput({
  value,
  onChange,
  onCommit,
  onCancel,
  mono = false,
  autoFocus,
  inputRef,
  testId,
}: {
  value: string;
  onChange: (value: string) => void;
  onCommit: () => void;
  onCancel: () => void;
  mono?: boolean;
  autoFocus?: boolean;
  inputRef?: Ref<HTMLInputElement>;
  testId: string;
}) {
  // The blur of a focus handed to the row is no commit: Enter commits once, Escape never.
  const handing = useRef(false);
  const toRow = (input: HTMLInputElement) => {
    handing.current = true;
    giveFocusBack(input.closest<HTMLElement>(".lp-row"));
    handing.current = false;
  };
  return (
    <input
      ref={inputRef}
      autoFocus={autoFocus}
      className={cx("lp-rename", mono && "lp-rename--mono")}
      aria-label="Name"
      value={value}
      onChange={(e) => onChange(e.target.value)}
      onBlur={() => {
        if (!handing.current) onCommit();
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key !== "Enter" && e.key !== "Escape") return;
        toRow(e.currentTarget);
        if (e.key === "Enter") onCommit();
        else onCancel();
      }}
      onClick={(e) => e.stopPropagation()}
      data-testid={testId}
    />
  );
}
