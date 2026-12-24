// The text of a `when:` clause (ADR-0002 grammar, ADR-0011): one writer shared
// by the canvas pill (`formatWhenPill`) and the Run view's label
// (`conditionLabel`), which differ only in how they spell a field.

export const OP_SYMBOLS: Record<string, string> = {
  eq: "=",
  neq: "≠",
  lt: "<",
  lte: "≤",
  gt: ">",
  gte: "≥",
};

/** What an `any` with no member reads: the runtime never takes it. */
export const EMPTY_ANY = "never";

/** A grammar value as text: a list joined by commas. */
export function conditionValueList(value: unknown): string {
  return Array.isArray(value) ? value.join(", ") : String(value);
}

function isClauseMap(value: unknown): value is Record<string, unknown> {
  return value != null && typeof value === "object" && !Array.isArray(value);
}

/** Turns an operand into what is shown: the value of a `$var` on a Run (CORE-624). */
export type OperandReader = (value: unknown) => unknown;

const asWritten: OperandReader = (value) => value;

function predicateParts(
  field: string,
  predicate: unknown,
  label: (field: string) => string,
  value: OperandReader,
): string[] {
  if (!isClauseMap(predicate)) return [label(field)];
  return Object.entries(predicate).map(([op, operand]) => {
    const shown = value(operand);
    if (op === "in") return `${label(field)} in [${conditionValueList(shown)}]`;
    if (op === "not_in") return `${label(field)} not in [${conditionValueList(shown)}]`;
    return `${label(field)} ${OP_SYMBOLS[op] ?? op} ${String(shown)}`;
  });
}

/**
 * The members of an `any`, each read as a simple condition, joined by « or ».
 * `value`: what an operand shows, the operand as written by default.
 */
export function disjunctionText(
  members: unknown[],
  label: (field: string) => string,
  value: OperandReader = asWritten,
): string {
  if (members.length === 0) return EMPTY_ANY;
  return members
    .map((member) => (isClauseMap(member) ? clauseText(member, label, value) : JSON.stringify(member)))
    .join(" or ");
}

/**
 * A clause map read as text: its predicates joined by « and », the disjunction
 * `any` as « A or B » (CORE-537), bracketed when it sits beside other
 * predicates. `label` spells a field; `value` gives an operand what it shows
 * (only operands: a field named `$x` is never resolved, as on the daemon).
 * `""` for an empty map.
 */
export function clauseText(
  when: Record<string, unknown>,
  label: (field: string) => string,
  value: OperandReader = asWritten,
): string {
  const entries = Object.entries(when);
  const parts: string[] = [];
  for (const [field, predicate] of entries) {
    if (field === "any" && Array.isArray(predicate)) {
      const text = disjunctionText(predicate, label, value);
      parts.push(entries.length > 1 && predicate.length > 1 ? `(${text})` : text);
    } else {
      parts.push(...predicateParts(field, predicate, label, value));
    }
  }
  return parts.join(" and ");
}
