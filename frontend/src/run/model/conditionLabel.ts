/**
 * The reading of an edge's condition in Mode Chat's Path (CORE-463): a short
 * line derived from the `when:` clause (ADR-0002 grammar, ADR-0011) or the
 * `else` fallback. Pure; the canvas's own pill is `formatWhenPill`, both
 * written by `clauseText`.
 */

import { clauseText, conditionValueList, disjunctionText, type OperandReader } from "../../lib/conditionText";

/** `has_design_work` -> `Has design work`; a qualified (`port.field`), `$variable` key stays as written. */
function fieldLabel(field: string): string {
  if (field.includes(".") || field.startsWith("$")) return field;
  const words = field.replace(/_/g, " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/**
 * The readable label of an edge's condition: `Verdict = Pass`, `else`, `always`.
 * `value`: what an operand shows, on a Run the value of its `$var` (CORE-624).
 */
export function conditionLabel(when: unknown, isElse: boolean, value?: OperandReader): string {
  if (isElse) return "else";
  if (typeof when === "string") return when.trim() === "" ? "always" : when;
  if (when == null || typeof when !== "object" || Array.isArray(when)) return "always";
  const label = clauseText(when as Record<string, unknown>, fieldLabel, value);
  return label === "" ? "always" : label;
}

export interface ConditionPredicate {
  field: string;
  /** The grammar's operator word (`eq`, `not_in`…). */
  op: string;
  value: string;
}

/** The predicates of a clause, one row each, for the detail under the label; `value` as in {@link conditionLabel}. */
export function conditionPredicates(when: unknown, value: OperandReader = (operand) => operand): ConditionPredicate[] {
  if (when == null || typeof when !== "object" || Array.isArray(when)) return [];
  const rows: ConditionPredicate[] = [];
  for (const [field, predicate] of Object.entries(when as Record<string, unknown>)) {
    if (field === "any" && Array.isArray(predicate)) {
      rows.push({ field, op: "", value: disjunctionText(predicate, fieldLabel, value) });
      continue;
    }
    if (predicate == null || typeof predicate !== "object" || Array.isArray(predicate)) {
      rows.push({ field, op: "", value: JSON.stringify(predicate) });
      continue;
    }
    for (const [op, operand] of Object.entries(predicate as Record<string, unknown>)) {
      rows.push({ field, op, value: conditionValueList(value(operand)) });
    }
  }
  return rows;
}
