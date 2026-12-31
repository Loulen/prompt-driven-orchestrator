import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { BehindContext } from "../shared/lib/behindLayer";
import { markFocusGivenBack } from "../shared/ui/kit/focusGivenBack";

/**
 * One of the two layers of the shell that can be open together (New Run, the surfaces
 * under the top bar). Behind the other, it is inert and takes `behindClassName`. In front,
 * it has no class: no stacking context, so what it holds keeps its order with the rest of
 * the app. Always the same element, so moving it behind or in front remounts nothing.
 */
export default function AppLayer({
  behind,
  behindClassName,
  returnFocus = false,
  children,
  "data-testid": testId,
}: {
  behind: boolean;
  behindClassName: string;
  /** Back in front, the focus returns to the last control that had it here. */
  returnFocus?: boolean;
  children: ReactNode;
  "data-testid"?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const lastFocused = useRef<HTMLElement | null>(null);

  // Gone behind, it lets go of the focus at once: the engine takes it out of an inert
  // element only later, and a key pressed meanwhile would still land here.
  useLayoutEffect(() => {
    const active = document.activeElement;
    if (returnFocus && behind && active instanceof HTMLElement && ref.current?.contains(active)) active.blur();
  }, [behind, returnFocus]);

  // Passive: it runs after a dialog closing in the same commit gave the focus to its opener.
  const wasBehind = useRef(behind);
  useEffect(() => {
    const back = wasBehind.current && !behind;
    wasBehind.current = behind;
    if (!returnFocus || !back) return;
    const give = (target: HTMLElement | null | undefined) => {
      if (!target?.isConnected) return false;
      markFocusGivenBack(target);
      target.focus({ preventScroll: true });
      return document.activeElement === target;
    };
    if (!give(lastFocused.current)) give(ref.current?.querySelector<HTMLElement>('[role="dialog"]'));
  }, [behind, returnFocus]);

  return (
    <div
      ref={ref}
      inert={behind}
      className={behind ? behindClassName : undefined}
      data-testid={testId}
      onFocusCapture={(event) => {
        lastFocused.current = event.target;
      }}
    >
      <BehindContext value={behind}>{children}</BehindContext>
    </div>
  );
}
