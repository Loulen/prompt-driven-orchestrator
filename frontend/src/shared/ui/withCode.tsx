import { Fragment, type ReactNode } from "react";

/** Render `\`code\`` fragments as mono, so a text (a tour card, a diagnostic
 *  of the daemon) can name a field, a value or a Run the way the UI spells it
 *  without carrying JSX. */
export function withCode(text: string): ReactNode {
  return text.split(/(`[^`]+`)/g).map((part, i) =>
    part.startsWith("`") && part.endsWith("`") && part.length > 1 ? (
      <code key={i} className="d-code">
        {part.slice(1, -1)}
      </code>
    ) : (
      <Fragment key={i}>{part}</Fragment>
    ),
  );
}
