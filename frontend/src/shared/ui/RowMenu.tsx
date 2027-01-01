import { useCallback, useId, useRef, useState, type ComponentProps, type ReactNode, type SyntheticEvent } from "react";
import { MenuReasonsContext } from "./menuReasons";
import { MoreHorizontal } from "lucide-react";
import { cn } from "@/shared/lib/utils";
import { giveFocusBack } from "./kit/focusGivenBack";
import { MenuReasons } from "./kit/menu";
import { keepRowKeys } from "./leftList/rowKeys";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "./dropdown-menu";

/** The menu's clicks and keys stay in it: the row is neither selected nor driven. */
const stop = (event: SyntheticEvent) => event.stopPropagation();

/** Nothing has the focus: the next Tab would start from the top of the page. */
const focusDropped = () => !document.activeElement || document.activeElement === document.body;

/**
 * The « ⋯ » menu of a list row (#30): a `MoreHorizontal` trigger, the last
 * entry of the row's hover bar (which stays while the menu is open), that
 * opens the shared `DropdownMenu`. Its entries: the row's verbs, the
 * extensions' groups (`ExtensionMenuGroups`), then the destructive entry.
 */
export default function RowMenu({
  label,
  testId,
  reasons = [],
  children,
}: {
  /** The trigger's accessible name (`More actions for <row>`). */
  label: string;
  testId?: string;
  /**
   * Why its greyed entries are greyed (CORE-205, option B): each sentence
   * once, on a line at the foot of the menu with a lock, rather than a
   * tooltip per entry.
   */
  reasons?: readonly string[];
  children: ReactNode;
}) {
  const [reported, setReported] = useState<Readonly<Record<string, readonly string[]>>>({});
  const report = useCallback(
    (source: string, more: readonly string[]) =>
      setReported((before) =>
        (before[source] ?? []).join("\n") === more.join("\n") ? before : { ...before, [source]: more },
      ),
    [],
  );
  const all = [...new Set([...reasons, ...Object.values(reported).flat()])];
  const reasonsId = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const content = useRef<HTMLDivElement>(null);
  // Closing gives the focus back to the button at once, before what the picked
  // entry opens is rendered: a dialog then finds the button as its opener, and
  // the input of Rename takes the focus after it. A focus already elsewhere
  // (Tab) stays there.
  const onOpenChange = (open: boolean) => {
    if (!open && (focusDropped() || content.current?.contains(document.activeElement))) giveFocusBack(trigger.current);
  };
  // A click outside drops the focus to the page after that: it is given back
  // once the menu has left. Never Base UI's own return, which knows nothing of
  // a button hidden with its row's bar.
  const onClosed = () => {
    if (focusDropped()) giveFocusBack(trigger.current);
    return false;
  };
  return (
    <DropdownMenu onOpenChange={onOpenChange}>
      {/* Its keys go up, as the row's own do: the app's shortcuts (Ctrl+K) and
          the list's (Ctrl+A, Escape, Delete on a selection) must work from the
          button the focus comes back to. Those of the row itself stay off it. */}
      <DropdownMenuTrigger
        ref={trigger}
        aria-label={label}
        title="More actions"
        data-testid={testId}
        onClick={stop}
        onKeyDown={keepRowKeys}
        className="d-icon d-icon--sm"
      >
        <MoreHorizontal size={12} strokeWidth={1.5} aria-hidden />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        ref={content}
        align="end"
        className="w-56"
        finalFocus={onClosed}
        onClick={stop}
        onKeyDown={stop}
        aria-describedby={all.length > 0 ? reasonsId : undefined}
        data-testid={testId ? `${testId}-content` : undefined}
      >
        <MenuReasonsContext.Provider value={report}>{children}</MenuReasonsContext.Provider>
        <MenuReasons reasons={all} id={reasonsId} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * An entry of a `RowMenu`, at the row's text size. With `disabledReason`
 * (CORE-205), it stays, greyed and inert; the menu says the reason at its foot
 * (`RowMenu`'s `reasons`).
 */
export function RowMenuItem({
  className,
  disabledReason,
  disabled,
  ...props
}: ComponentProps<typeof DropdownMenuItem> & { disabledReason?: string }) {
  return (
    <DropdownMenuItem
      className={cn("cursor-pointer text-sm [&_svg:not([class*='size-'])]:size-3.5", className)}
      disabled={disabled || !!disabledReason}
      {...props}
    />
  );
}

/** The size the extension groups of a `RowMenu` render their entries at. */
export const ROW_MENU_EXTENSION_ITEM = "cursor-pointer text-sm";
