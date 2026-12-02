/**
 * The declared variables (CONTEXT.md « Variables d'environnement déclarées »): name=value
 * pairs put in the environment of a Run's sessions, on four layers merged by name
 * (instance < Project < Run < node). This module is the editors' pure side: the rows a
 * layer is edited as, the name rule the daemon applies, the inherited layers merged for
 * display, the token insertion and the body a layer is written with.
 */

import type { DeclaredVar } from "../../shared/generated/DeclaredVar";
import type { EnvLayer } from "../../shared/generated/EnvLayer";
import { CORE_NAME } from "../../shared/ui/brand/brand";

/** The tokens a value may cite, replaced at each session's launch. */
export const ENV_TOKENS = ["{run_id}", "{node_id}", "{iter}", "{run_dir}", "{worktree}", "{repo}"] as const;

/** How a secret's value reads: it is never read back. */
export const SECRET_MASK = "••••••••";

/** One variable of the layer being edited. */
export interface EnvRow {
  /** Local identity of the row (React key, focus), never sent. */
  key: string;
  name: string;
  value: string;
  secret: boolean;
  /**
   * The daemon stores a secret under this name and never gives it back: the input
   * starts blank and, left blank while the row is secret, keeps the stored value
   * (written with `value: null`). The eye does not forget it.
   */
  stored: boolean;
  /** The row redefines an inherited variable (the `+` of an inherited row). */
  override?: boolean;
}

/** A variable of a coarser layer, as the layer being edited inherits it. */
export interface InheritedVar {
  name: string;
  /** `null` for a secret. */
  value: string | null;
  secret: boolean;
  layer: EnvLayer;
}

let sequence = 0;
function nextKey(): string {
  sequence += 1;
  return `env-${sequence}`;
}

export function blankRow(): EnvRow {
  return { key: nextKey(), name: "", value: "", secret: false, stored: false };
}

/** The rows of a layer as the daemon answered it (secrets masked). */
export function rowsOf(vars: DeclaredVar[]): EnvRow[] {
  return vars.map((v) => ({
    key: nextKey(),
    name: v.name,
    value: v.value ?? "",
    secret: v.secret,
    stored: v.secret && v.value === null,
  }));
}

/** A row redefining an inherited variable in the layer being edited. */
export function overrideRow(inherited: InheritedVar): EnvRow {
  return {
    key: nextKey(),
    name: inherited.name,
    // A secret is never read back: the override types its own value.
    value: inherited.secret ? "" : (inherited.value ?? ""),
    secret: inherited.secret,
    stored: false,
    override: true,
  };
}

/**
 * Why `name` cannot be declared, or `null` when it can: the daemon's rule and wording
 * (`name_refusal`), so the editor says what the `400` would.
 */
export function nameRefusal(name: string): string | null {
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) {
    return `\`${name}\` is not a valid variable name (letters, digits and _, not starting with a digit)`;
  }
  if (name === "PATH" || name === "HOME" || name.startsWith(`${CORE_NAME}_`)) {
    return `\`${name}\` is reserved by ${CORE_NAME} (PATH, HOME, ${CORE_NAME}_*): it cannot be declared`;
  }
  return null;
}

/** A row with neither a name nor a value: dropped from the layer, never refused. */
export function isBlank(row: EnvRow): boolean {
  return row.name.trim() === "" && row.value === "" && !row.stored;
}

/**
 * Why a row cannot be written with a blank value, or `null` when it can: a stored
 * secret made plain would be emptied, a secret with nothing stored would be empty.
 */
function blankValueError(row: EnvRow): string | null {
  if (row.stored) return row.secret ? null : "Type a value to unmark the secret";
  if (!row.secret) return null;
  return row.override ? "Type a value or remove the override" : "Type the secret's value";
}

/** Row key -> the refusal its name meets (invalid, reserved, or a second declaration). */
export function rowErrors(rows: EnvRow[]): Map<string, string> {
  const errors = new Map<string, string>();
  const seen = new Set<string>();
  for (const row of rows) {
    if (isBlank(row)) continue;
    const name = row.name.trim();
    if (name === "") {
      errors.set(row.key, "A variable needs a name");
      continue;
    }
    const refusal = nameRefusal(name);
    if (refusal) errors.set(row.key, refusal);
    else if (seen.has(name)) errors.set(row.key, `\`${name}\` is declared twice`);
    else if (row.value === "") {
      const blank = blankValueError(row);
      if (blank) errors.set(row.key, blank);
    }
    seen.add(name);
  }
  return errors;
}

/**
 * The layer as it is written: blank rows dropped, names trimmed, a stored secret left
 * blank sent with `value: null` (the daemon keeps its value).
 */
export function toDeclared(rows: EnvRow[]): DeclaredVar[] {
  return rows
    .filter((row) => !isBlank(row))
    .map((row) => ({
      name: row.name.trim(),
      value: row.secret && row.stored && row.value === "" ? null : row.value,
      secret: row.secret,
    }));
}

/** Whether the rows write something else than the layer as loaded. */
export function sameLayer(rows: EnvRow[], loaded: DeclaredVar[]): boolean {
  return JSON.stringify(toDeclared(rows)) === JSON.stringify(toDeclared(rowsOf(loaded)));
}

/**
 * The coarser layers merged by name, coarsest first: a finer layer redefining a name
 * takes its place (and its From), in the order the names first appeared.
 */
export function mergeInherited(layers: { layer: EnvLayer; vars: DeclaredVar[] }[]): InheritedVar[] {
  const merged = new Map<string, InheritedVar>();
  for (const { layer, vars } of layers) {
    for (const v of vars) merged.set(v.name, { name: v.name, value: v.value, secret: v.secret, layer });
  }
  return [...merged.values()];
}

/** The names the layer being edited redefines. */
export function overriddenNames(rows: EnvRow[]): Set<string> {
  return new Set(rows.filter((row) => !isBlank(row)).map((row) => row.name.trim()));
}

/** `token` typed into `value` over the selection [start, end), and where the caret lands. */
export function insertToken(
  value: string,
  token: string,
  start: number | null,
  end: number | null,
): { value: string; caret: number } {
  const from = start ?? value.length;
  const to = end ?? from;
  return { value: value.slice(0, from) + token + value.slice(to), caret: from + token.length };
}

/** The collapsed line of an editor: « 4 inherited (instance, project) · none set for this Run ». */
export function envSummary(inherited: InheritedVar[], rows: EnvRow[], scope: string): string {
  const layers = [...new Set(inherited.map((v) => v.layer))];
  const head =
    inherited.length === 0 ? "nothing inherited" : `${inherited.length} inherited (${layers.join(", ")})`;
  const own = rows.filter((row) => !isBlank(row)).length;
  return `${head} · ${own === 0 ? "none" : own} set for this ${scope}`;
}
