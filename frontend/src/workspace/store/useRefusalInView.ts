import { useEffect, useRef } from "react";

/**
 * Brings the message of a refusal into view in the Project modal (CORE-736): its
 * body scrolls, so a refused Save could leave the reason out of sight.
 *
 * `error` is the form's own message. The variables' one (`envRef`) counts only when
 * a Save just ended: it also says that they failed to load, which must not move the
 * form as it opens. `error` goes first: each Save clears it, not an older variable's.
 */
export function useRefusalInView(submitting: boolean, error: string | null) {
  const formRef = useRef<HTMLDivElement>(null);
  const envRef = useRef<HTMLSpanElement>(null);
  const wasSubmitting = useRef(false);
  useEffect(() => {
    const ended = wasSubmitting.current && !submitting;
    wasSubmitting.current = submitting;
    if (submitting) return;
    const message = error ? formRef.current : ended ? envRef.current : null;
    message?.scrollIntoView?.({ block: "nearest" });
  }, [submitting, error]);
  return { formRef, envRef };
}
