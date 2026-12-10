/**
 * The reading of an edge's condition in Mode Chat's Path (CORE-463): a short
 * line derived from the `when:` clause (ADR-0002 grammar, ADR-0011) or the
 * `else` fallback. Pure; the canvas's own pill is `formatWhenPill`.
 */

const SYMBOLS: Record<string, string> = {
  eq: "=",
  neq: "≠",
  lt: "<",
  lte: "≤",
  gt: ">",
  gte: "≥",
};

/** `has_design_work` -> `Has design work`; a qualified (`port.field`), `$variable` key stays as written. */
function fieldLabel(field: string): string {
  if (field.includes(".") || field.startsWith("$")) return field;
  const words = field.replace(/_/g, " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function listOf(value: unknown): string {
  return Array.isArray(value) ? value.join(", ") : String(value);
}

function predicateParts(field: string, predicate: unknown): string[] {
  if (predicate == null || typeof predicate !== "object" || Array.isArray(predicate)) {
    return [fieldLabel(field)];
  }
  return Object.entries(predicate as Record<string, unknown>).map(([op, value]) => {
    if (op === "in") return `${fieldLabel(field)} in [${listOf(value)}]`;
    if (op === "not_in") return `${fieldLabel(field)} not in [${listOf(value)}]`;
    return `${fieldLabel(field)} ${SYMBOLS[op] ?? op} ${String(value)}`;
  });
}

function clauseLabel(when: Record<string, unknown>): string {
  const parts: string[] = [];
  for (const [field, predicate] of Object.entries(when)) {
    if (field === "any" && Array.isArray(predicate)) {
      parts.push(
        predicate
          .map((c) => (c && typeof c === "object" ? clauseLabel(c as Record<string, unknown>) : String(c)))
          .join(" OR "),
      );
    } else {
      parts.push(...predicateParts(field, predicate));
    }
  }
  return parts.join(" AND ");
}

/** The readable label of an edge's condition: `Verdict = Pass`, `else`, `always`. */
export function conditionLabel(when: unknown, isElse: boolean): string {
  if (isElse) return "else";
  if (typeof when === "string") return when.trim() === "" ? "always" : when;
  if (when == null || typeof when !== "object" || Array.isArray(when)) return "always";
  const label = clauseLabel(when as Record<string, unknown>);
  return label === "" ? "always" : label;
}

export interface ConditionPredicate {
  field: string;
  /** The grammar's operator word (`eq`, `not_in`…). */
  op: string;
  value: string;
}

/** The predicates of a clause, one row each, for the detail under the label. */
export function conditionPredicates(when: unknown): ConditionPredicate[] {
  if (when == null || typeof when !== "object" || Array.isArray(when)) return [];
  const rows: ConditionPredicate[] = [];
  for (const [field, predicate] of Object.entries(when as Record<string, unknown>)) {
    if (field === "any" || predicate == null || typeof predicate !== "object" || Array.isArray(predicate)) {
      rows.push({ field, op: "", value: JSON.stringify(predicate) });
      continue;
    }
    for (const [op, value] of Object.entries(predicate as Record<string, unknown>)) {
      rows.push({ field, op, value: listOf(value) });
    }
  }
  return rows;
}
