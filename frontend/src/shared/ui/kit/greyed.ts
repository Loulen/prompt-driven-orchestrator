import type * as React from "react";

/**
 * The props a control greyed for `reason` takes instead of its own:
 * `aria-disabled`, and a click or a key that does nothing.
 */
export function greyedFor<E extends HTMLElement>(
  reason: string | undefined,
  { onClick, onKeyDown }: Pick<React.HTMLAttributes<E>, "onClick" | "onKeyDown">,
): Pick<React.HTMLAttributes<E>, "onClick" | "onKeyDown" | "aria-disabled"> {
  if (!reason) return { onClick, onKeyDown };
  return {
    "aria-disabled": true,
    onClick: (e) => {
      e.preventDefault();
      e.stopPropagation();
    },
    onKeyDown: (e) => {
      // Tab and the arrows still move; Enter and Space do nothing.
      if (e.key === "Enter" || e.key === " ") e.preventDefault();
      onKeyDown?.(e);
    },
  };
}
