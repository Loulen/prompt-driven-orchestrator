// The Value of a condition row, between the text of its field and the value the
// `when:` clause holds (ADR-0002). The daemon compares strictly on types
// (`yaml_values_equal`): a number written as a text never matches, so the type
// is settled here.
import type { ConditionRow } from "./whenClause";

/** What the value of a row depends on. */
export type ConditionValueSource = Pick<ConditionRow, "op" | "value" | "valueType">;

function readsAsNumber(value: string): boolean {
  return value.trim() !== "" && !isNaN(Number(value));
}

/** A text's value: a number when it reads as one, unless the field is declared as text. */
function parseScalar(text: string, valueType: ConditionRow["valueType"]): string | number {
  return valueType !== "string" && readsAsNumber(text) ? Number(text) : text;
}

function isListItem(item: unknown): item is string | number {
  return typeof item === "string" || typeof item === "number";
}

/** The items of a list typed as a JSON array; `null` when the text is not one the panel can edit. */
function parseJsonList(text: string): (string | number)[] | null {
  try {
    const list: unknown = JSON.parse(text);
    return Array.isArray(list) && list.every(isListItem) ? list : null;
  } catch {
    return null;
  }
}

function parseList({ value, valueType }: ConditionValueSource): (string | number)[] {
  const json = parseJsonList(value);
  // In a JSON array the quotes say the type; a field declared as text still wins.
  if (json) return valueType === "string" ? json.map(String) : json;
  return value
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean)
    .map((item) => parseScalar(item, valueType));
}

/** The value a row writes in the clause. */
export function parseConditionValue(row: ConditionValueSource): unknown {
  if (row.op === "in" || row.op === "not_in") return parseList(row);
  // Canonical boolean: the toggle only ever produces "true"/"false".
  if (row.valueType === "bool") return row.value === "true";
  return parseScalar(row.value, row.valueType);
}

/**
 * The text a clause value is shown with. A list reads `a, b, c` when that text
 * gives the same list back, and as JSON otherwise (a text that looks like a
 * number, an item with a comma, an empty item): an untouched clause is always
 * written back unchanged.
 */
export function conditionValueText(val: unknown): string {
  if (!Array.isArray(val)) return String(val);
  const json = JSON.stringify(val);
  const plain = val.join(", ");
  return JSON.stringify(parseList({ op: "in", value: plain })) === json ? plain : json;
}

/** Whether two rows write the same value, whatever their texts (`1.` and `1`). */
export function encodesSame(a: ConditionValueSource, b: ConditionValueSource): boolean {
  return JSON.stringify(parseConditionValue(a)) === JSON.stringify(parseConditionValue(b));
}

/**
 * The type hint a clause value needs to come back unchanged through
 * `parseConditionValue`: a bool would be read back as a string, a string that
 * reads as a number as a number. Numbers infer back to themselves, and a list
 * carries its types in its text (`conditionValueText`).
 */
export function typeHintFor(val: unknown): ConditionRow["valueType"] {
  if (typeof val === "boolean") return "bool";
  if (typeof val === "string" && readsAsNumber(val)) return "string";
  return undefined;
}
