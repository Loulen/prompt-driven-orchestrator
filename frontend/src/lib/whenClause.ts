// Encoding helpers for `when:` clauses (ADR-0002 mechanical predicate grammar,
// ADR-0011 conditions-on-edges). A clause is `{ field: { op: value } }`, plus the
// disjunction `any: [clause, …]`. The UI edits a predicate as a row (output /
// field / operator / value); the edge detail panel (#147) works on the whole
// clause through `decodeWhen` / `encodeWhen` (CORE-541), which keep what it
// cannot represent as written.
//
// #843 — which output a row reads. An edge can carry several outputs of its
// source node (ADR-0073), and a condition reads ONE of them. The port is encoded
// in the field key itself:
//
//     when: { has_design_work: { eq: true } }        # one carried port, implicit
//     when: { design.has_design_work: { eq: true } } # several, port named
//
// So a single-port edge — every pre-#843 edge — keeps the exact clause it
// already had, and the canvas pill (`formatWhenPill`, which renders the key
// verbatim) reads `has_design_work = true` there and `design.has_design_work =
// true` on a multi-port edge, which is the spelling the design asked for.
//
// `iter` and `$variables` are never qualified: they belong to the region and the
// pipeline, not to any output's frontmatter.

import { defaultConditionPort } from "./edgePorts";

export const OPERATORS = ["eq", "neq", "lt", "lte", "gt", "gte", "in", "not_in"] as const;
export type Operator = (typeof OPERATORS)[number];

export interface ConditionRow {
  /**
   * The carried output whose frontmatter this row reads (#843). Always set on a
   * row the editor produced; `""` only for a row decoded from an edge that
   * carries nothing.
   */
  port: string;
  field: string;
  op: Operator;
  value: string;
  /**
   * Type hint for `value` coercion. `"bool"` forces the written value to a
   * canonical YAML boolean (`true`/`false`) rather than a string, resolving the
   * true / 1 / True ambiguity (#147). `"string"` keeps a value that reads as a
   * number (`"42"`) a string. Absent means "infer" (numeric → number, otherwise
   * string). `decodeWhen` sets it from the clause, so re-committing a row the
   * user did not touch writes back the type it was read with.
   */
  valueType?: "bool" | "string";
}

/**
 * Keys that name no output's frontmatter and so carry no qualifier: `iter` (the
 * enclosing region's counter), `$variables` (pipeline-scoped), and `any` (the
 * grammar's disjunction, ADR-0002 — its value is a list of clauses, not a
 * predicate on a field).
 */
export function isPortlessField(field: string): boolean {
  return field === "iter" || field === "any" || field.startsWith("$");
}

/**
 * Splits a clause key into `{port, field}`. A key is read as qualified only when
 * its prefix before the first `.` is one of the ports the edge actually carries
 * — a frontmatter field legitimately named `a.b` on an edge that carries no port
 * `a` stays one field name, which is the only reading that cannot corrupt an
 * existing file.
 */
export function splitFieldKey(
  key: string,
  ports: string[],
): { port: string; field: string } {
  const dot = key.indexOf(".");
  if (dot > 0) {
    const prefix = key.slice(0, dot);
    if (ports.includes(prefix)) {
      return { port: prefix, field: key.slice(dot + 1) };
    }
  }
  return { port: defaultConditionPort(ports), field: key };
}

/**
 * The clause key a row writes: qualified with its output as soon as the edge
 * carries more than one, bare while it carries one (where the port is implicit
 * and re-qualifying it would rewrite every existing pipeline).
 */
export function fieldKey(row: ConditionRow, ports: string[]): string {
  if (ports.length <= 1 || isPortlessField(row.field) || !row.port) return row.field;
  return `${row.port}.${row.field}`;
}

/**
 * The grammar's map of field → predicate. A `when` the YAML holds as anything
 * else (a bare string) is the author's: passed through as is, never walked
 * key by key — a string would come back as `{"0": "i", "1": "t", …}`.
 */
function isClauseMap(when: unknown): when is Record<string, unknown> {
  return when != null && typeof when === "object" && !Array.isArray(when);
}

/**
 * Re-encodes a clause for a new set of carried ports (#843). Called when the
 * Outputs section ticks or unticks a port, and when a port rename reaches the
 * edges: the qualification changes shape (bare ⇄ `port.field`), and a key
 * reading a port that is no longer carried is re-pointed at one that still is
 * rather than left dangling (ADR-0073 §3).
 *
 * Rewrites KEYS ONLY (those of each `any:` member too), never round-trips
 * through `ConditionRow`s: a port tick must not be able to touch a predicate.
 */
export function requalifyWhen(
  when: unknown,
  fromPorts: string[],
  toPorts: string[],
): Record<string, unknown> | null {
  // Not a map: returned as the edge holds it (typed as the grammar's map, like `EdgeDef.when`).
  if (!isClauseMap(when)) return (when ?? null) as Record<string, unknown> | null;
  if (Object.keys(when).length === 0) return null;
  const fallback = defaultConditionPort(toPorts);
  const out: Record<string, unknown> = {};
  for (const [key, predicate] of Object.entries(when)) {
    if (key === "any" && Array.isArray(predicate)) {
      // Each member of the disjunction is a clause of its own (CORE-541).
      out.any = predicate.map((m) => (isClauseMap(m) ? requalifyWhen(m, fromPorts, toPorts) ?? m : m));
      continue;
    }
    const { port, field } = splitFieldKey(key, fromPorts);
    const nextPort = toPorts.includes(port) ? port : fallback;
    out[fieldKey({ port: nextPort, field, op: "eq", value: "" }, toPorts)] = predicate;
  }
  return out;
}

/**
 * Renames the outputs a clause's keys point at (#843), keeping the same number
 * of carried ports. Called when a source node's output port is renamed: without
 * it the qualifier would still name the old port, `requalifyWhen` would find it
 * uncarried, and the clause would silently jump to another output.
 *
 * Keys only, like `requalifyWhen` — the row model is lossy.
 */
export function renameWhenPorts(
  when: unknown,
  ports: string[],
  rename: Map<string, string>,
): Record<string, unknown> | null {
  // Not a map: returned as the edge holds it (typed as the grammar's map, like `EdgeDef.when`).
  if (!isClauseMap(when)) return (when ?? null) as Record<string, unknown> | null;
  if (Object.keys(when).length === 0) return null;
  if (rename.size === 0) return when;
  const renamed = ports.map((p) => rename.get(p) ?? p);
  const out: Record<string, unknown> = {};
  for (const [key, predicate] of Object.entries(when)) {
    if (key === "any" && Array.isArray(predicate)) {
      out.any = predicate.map((m) => (isClauseMap(m) ? renameWhenPorts(m, ports, rename) ?? m : m));
      continue;
    }
    const { port, field } = splitFieldKey(key, ports);
    const nextPort = rename.get(port) ?? port;
    out[fieldKey({ port: nextPort, field, op: "eq", value: "" }, renamed)] = predicate;
  }
  return out;
}

/** What tells one row from another: no two rows share a port, a field and an operator. */
export function conditionKey(row: ConditionRow): string {
  return `${row.port}\u0000${row.field}\u0000${row.op}`;
}

/**
 * The rows in the order the editor last showed them. A clause groups its rows
 * by field (`{ verdict: { eq, neq } }`), so a condition added on a field
 * already used would come back next to it, not last: `order` (the keys of the
 * rows as shown) puts each where it was. A row `order` does not know (an undo,
 * an outside write) comes after, in the clause's order.
 */
export function inShownOrder(rows: ConditionRow[], order: readonly string[]): ConditionRow[] {
  const rank = new Map(order.map((key, i) => [key, i]));
  const known = rows.filter((r) => rank.has(conditionKey(r)));
  known.sort((a, b) => rank.get(conditionKey(a))! - rank.get(conditionKey(b))!);
  return [...known, ...rows.filter((r) => !rank.has(conditionKey(r)))];
}

/**
 * The type hint a clause value needs to come back unchanged through
 * `parseValue`: a bool would be read back as a string, a string that reads as a
 * number as a number. Numbers and lists infer back to themselves.
 */
function typeHintFor(val: unknown): ConditionRow["valueType"] {
  if (typeof val === "boolean") return "bool";
  if (typeof val === "string" && readsAsNumber(val)) return "string";
  return undefined;
}

function readsAsNumber(value: string): boolean {
  return value.trim() !== "" && !isNaN(Number(value));
}

function parseValue(row: ConditionRow): unknown {
  if (row.op === "in" || row.op === "not_in") {
    try {
      const arr = JSON.parse(row.value);
      if (Array.isArray(arr)) return arr;
    } catch {
      // fall through to comma-splitting
    }
    return row.value.split(",").map((s) => s.trim()).filter(Boolean);
  }
  if (row.valueType === "bool") {
    // Canonical boolean: the toggle only ever produces "true"/"false".
    return row.value === "true";
  }
  if (row.valueType === "string") return row.value;
  return readsAsNumber(row.value) ? Number(row.value) : row.value;
}

// ---------------------------------------------------------------------------
// CORE-541 — the whole clause as the edge panel edits it, without loss.
//
// `whenToRows` / `rowsToWhen` only know flat AND rows: rebuilding a clause from
// them dropped an `any:` group on the first gesture. The panel works on a
// `WhenModel` instead: the AND rows, the « Any of » group (one clause per
// member, OR-ed), and everything else the panel cannot represent, kept as
// written. `encodeWhen(decodeWhen(when))` gives `when` back key for key and in
// the same order; a gesture on one row only rewrites that row.

/** One member of the `any:` group: a clause the panel edits as one row, or one it keeps as written. */
export type AnyMember = { row: ConditionRow } | { kept: unknown };

export interface WhenModel {
  /** The AND-ed rows, one per field / operator. */
  rows: ConditionRow[];
  /** The `any:` group; `null` when the clause has none. */
  any: AnyMember[] | null;
  /**
   * What the panel cannot represent (an unknown operator, a value of no
   * editable type, an `any` that is not a list…), by key: written back as is.
   */
  kept: Record<string, unknown>;
  /** The clause as the edge held it: the key order a re-encoded clause follows. */
  source: Record<string, unknown> | null;
  /** A `when` that is not the grammar's map: the panel shows it, never rewrites it. */
  opaque?: unknown;
}

/**
 * A decoded row remembers the key it was read from, so re-encoding a row the
 * user did not move writes that key again (a bare key on a multi-output edge
 * stays bare).
 */
type SourcedRow = ConditionRow & { sourceKey?: string };

function isOperator(op: string): op is Operator {
  return (OPERATORS as readonly string[]).includes(op);
}

/**
 * Whether `op: val` comes back unchanged through a row: a list only under
 * `in` / `not_in` (and those only with a list), a scalar elsewhere.
 */
function isEditableValue(op: Operator, val: unknown): boolean {
  if (op === "in" || op === "not_in") {
    return Array.isArray(val) && val.every((v) => typeof v === "string" || typeof v === "number");
  }
  return typeof val === "string" || typeof val === "number" || typeof val === "boolean";
}

function decodeRow(key: string, op: Operator, val: unknown, ports: string[]): SourcedRow {
  const { port, field } = splitFieldKey(key, ports);
  const value = Array.isArray(val) ? JSON.stringify(val) : String(val);
  const valueType = typeHintFor(val);
  return valueType
    ? { port, field, op, value, valueType, sourceKey: key }
    : { port, field, op, value, sourceKey: key };
}

/** The key a row writes: the one it was read from while it still reads the same output and field. */
function rowKey(row: SourcedRow, ports: string[]): string {
  if (row.sourceKey !== undefined) {
    const read = splitFieldKey(row.sourceKey, ports);
    if (read.port === row.port && read.field === row.field) return row.sourceKey;
  }
  return fieldKey(row, ports);
}

/** A member of `any:` the panel edits as a row: one field, one operator, an editable value. */
function decodeMember(member: unknown, ports: string[]): AnyMember {
  if (!isClauseMap(member)) return { kept: member };
  const entries = Object.entries(member);
  if (entries.length !== 1) return { kept: member };
  const [key, predicate] = entries[0];
  if (key === "any" || !isClauseMap(predicate)) return { kept: member };
  const ops = Object.entries(predicate);
  if (ops.length !== 1) return { kept: member };
  const [op, val] = ops[0];
  if (!isOperator(op) || !isEditableValue(op, val)) return { kept: member };
  return { row: decodeRow(key, op, val, ports) };
}

export function decodeWhen(when: unknown, ports: string[] = []): WhenModel {
  if (when == null) return { rows: [], any: null, kept: {}, source: null };
  if (!isClauseMap(when)) return { rows: [], any: null, kept: {}, source: null, opaque: when };
  const rows: ConditionRow[] = [];
  const kept: Record<string, unknown> = {};
  let any: AnyMember[] | null = null;
  for (const [key, predicate] of Object.entries(when)) {
    if (key === "any" && Array.isArray(predicate)) {
      any = predicate.map((member) => decodeMember(member, ports));
      continue;
    }
    if (key === "any" || !isClauseMap(predicate)) {
      kept[key] = predicate;
      continue;
    }
    const keptOps: Record<string, unknown> = {};
    for (const [op, val] of Object.entries(predicate)) {
      if (isOperator(op) && isEditableValue(op, val)) rows.push(decodeRow(key, op, val, ports));
      else keptOps[op] = val;
    }
    if (Object.keys(keptOps).length > 0) kept[key] = keptOps;
  }
  return { rows, any, kept, source: when };
}

/** `fresh`'s keys in `source`'s order, the new ones after; one level down too (a predicate's operators). */
function inSourceOrder(fresh: Record<string, unknown>, source: Record<string, unknown> | null): Record<string, unknown> {
  if (!source) return fresh;
  const out: Record<string, unknown> = {};
  const keys = [...Object.keys(source).filter((k) => k in fresh), ...Object.keys(fresh).filter((k) => !(k in source))];
  for (const key of keys) {
    const value = fresh[key];
    const before = source[key];
    out[key] = key !== "any" && isClauseMap(value) && isClauseMap(before) ? inSourceOrder(value, before) : value;
  }
  return out;
}

function encodeMember(member: AnyMember, ports: string[]): unknown {
  if ("kept" in member) return member.kept;
  return { [rowKey(member.row, ports)]: { [member.row.op]: parseValue(member.row) } };
}

export function encodeWhen(model: WhenModel, ports: string[] = []): Record<string, unknown> | null {
  if (model.opaque !== undefined) return model.opaque as Record<string, unknown>;
  const fresh: Record<string, unknown> = {};
  for (const [key, predicate] of Object.entries(model.kept)) {
    fresh[key] = isClauseMap(predicate) ? { ...predicate } : predicate;
  }
  for (const row of model.rows) {
    const key = rowKey(row, ports);
    // A key kept as a scalar is never overwritten (the panel offers no row there).
    if (key in fresh && !isClauseMap(fresh[key])) continue;
    if (!(key in fresh)) fresh[key] = {};
    (fresh[key] as Record<string, unknown>)[row.op] = parseValue(row);
  }
  if (model.any !== null) fresh.any = model.any.map((member) => encodeMember(member, ports));
  const when = inSourceOrder(fresh, model.source);
  return Object.keys(when).length > 0 ? when : null;
}
