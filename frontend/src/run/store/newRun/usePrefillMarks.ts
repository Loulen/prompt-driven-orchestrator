import { useState } from "react";
import { prefillOf, type OpenIntent } from "../../model/openIntent";

/** A field of New Run an extension may prefill (API 0.22). */
export type PrefillField = "name" | "project" | "repo" | "input";

interface Marks {
  /** The open the marks belong to: a new open starts them again. */
  intent: OpenIntent | null;
  /** The prefilled fields the form has shown with their value. */
  seen: ReadonlySet<PrefillField>;
  /** Those modified since: their mark is gone for good. */
  touched: ReadonlySet<PrefillField>;
}

const NONE: ReadonlySet<PrefillField> = new Set();

/**
 * The marks of New Run opened prefilled (CONTEXT.md « ouvrir New Run
 * prérempli »): each field the prefill gave wears a mark from the moment it
 * shows that value until its first modification, then never again in this
 * open. A field the form did not take (a Projet it does not offer) is never
 * marked. Without a prefill, nothing is.
 *
 * Judged during render (the form's own pattern): the values arrive over a few
 * renders, as the form seeds them.
 */
export function usePrefillMarks(
  open: boolean,
  openIntent: OpenIntent,
  values: { name: string | null; project: string | null; repo: string; input: string },
): { marked: (field: PrefillField) => boolean; prefilled: boolean; origin: string | null } {
  const prefill = open ? prefillOf(openIntent) : null;
  const [marks, setMarks] = useState<Marks>({ intent: null, seen: NONE, touched: NONE });

  const current: Marks = marks.intent === (prefill ? openIntent : null) ? marks : { intent: prefill ? openIntent : null, seen: NONE, touched: NONE };
  let next = current;
  if (prefill) {
    const given: Record<PrefillField, string | undefined> = {
      name: prefill.name,
      project: prefill.project,
      repo: prefill.repositories?.[0],
      input: prefill.input,
    };
    const shown: Record<PrefillField, string | null> = {
      name: values.name,
      project: values.project,
      repo: values.repo.trim(),
      input: values.input,
    };
    for (const field of Object.keys(given) as PrefillField[]) {
      const value = given[field];
      if (value === undefined || next.touched.has(field)) continue;
      if (shown[field] === value) {
        if (!next.seen.has(field)) next = { ...next, seen: new Set(next.seen).add(field) };
      } else if (next.seen.has(field)) {
        next = { ...next, touched: new Set(next.touched).add(field) };
      }
    }
  }
  if (next !== marks) setMarks(next);

  return {
    marked: (field) => prefill !== null && next.seen.has(field) && !next.touched.has(field),
    prefilled: prefill !== null,
    origin: prefill?.origin ?? null,
  };
}
