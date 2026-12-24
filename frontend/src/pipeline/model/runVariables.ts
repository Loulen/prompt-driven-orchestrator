// The value a Run applies to a pipeline variable (CONTEXT.md › Variables
// pipeline), as the daemon resolves it (`resolve_run_variables`): the value the
// Run was launched with, else the pipeline's declared default. One reader for
// the loop bounds, the cost caps and the operands of a `when:` clause.

/** A pipeline's declared variables, by name, with their default. */
export interface WithVariables {
  variables?: Readonly<Record<string, { default?: unknown } | undefined>> | null;
}

/** What a Run says about its variables: the values it was launched with. */
export interface RunVariableSource {
  variables?: Readonly<Record<string, unknown>> | null;
}

/** Reads a variable by name; `undefined` when nothing resolves it. */
export type VariableLookup = (name: string) => unknown;

/**
 * The value `name` takes on `run`: the one it was launched with, then the
 * declared default. `undefined` when neither is known.
 */
export function runVariableValue(
  name: string,
  pipeline: WithVariables | null | undefined,
  run: RunVariableSource | null | undefined,
): unknown {
  const launched = run?.variables?.[name];
  return launched !== undefined ? launched : pipeline?.variables?.[name]?.default;
}

/** {@link runVariableValue} bound to one pipeline and one Run. */
export function runVariableLookup(
  pipeline: WithVariables | null | undefined,
  run: RunVariableSource | null | undefined,
): VariableLookup {
  return (name) => runVariableValue(name, pipeline, run);
}

/**
 * An operand of a `when:` clause as the daemon compares it (`resolve_value`): a
 * `$name` string takes its value, a list is resolved item by item, anything
 * else is left as is. A `$name` nothing resolves stays `$name`.
 */
export function resolveOperand(value: unknown, lookup: VariableLookup): unknown {
  if (Array.isArray(value)) return value.map((item) => resolveOperand(item, lookup));
  if (typeof value !== "string" || !value.startsWith("$")) return value;
  const resolved = lookup(value.slice(1));
  return resolved === undefined ? value : resolved;
}
