import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { Eye, EyeOff, Plus, X } from "lucide-react";
import type { EnvLayer } from "../../../shared/generated/EnvLayer";
import { Button, IconButton, TextInput } from "../../../shared/ui/kit";
import {
  blankRow,
  ENV_TOKENS,
  insertToken,
  overriddenNames,
  overrideRow,
  rowErrors,
  SECRET_MASK,
  type EnvRow,
  type InheritedVar,
} from "../../model/envVars";

/**
 * The declared variables of one layer (CORE-382), on top of the coarser layers it
 * inherits: a grid Name / Value / secret / From / action. The inherited rows are read
 * only (dashed, greyed) with a `+` that redefines the name in this layer (once redefined,
 * the `+` stays and goes to the redefining row's value); the layer's
 * own rows are edited, a name the daemon would refuse in red with its reason under the
 * row. The token chips type into the value input last focused, at its caret.
 */
export default function EnvVarsEditor({
  rows,
  onChange,
  layer,
  inherited = [],
  disabled = false,
  testId = "env-editor",
}: {
  rows: EnvRow[];
  onChange: (rows: EnvRow[]) => void;
  /** The layer the rows belong to: their From. */
  layer: Exclude<EnvLayer, "node">;
  /** The coarser layers merged by name, finest winning. */
  inherited?: InheritedVar[];
  disabled?: boolean;
  testId?: string;
}) {
  const errors = useMemo(() => rowErrors(rows), [rows]);
  const overridden = useMemo(() => overriddenNames(rows), [rows]);
  const valueInputs = useRef(new Map<string, HTMLInputElement>());
  const [active, setActive] = useState<string | null>(null);
  const pendingCaret = useRef<{ key: string; caret: number } | null>(null);

  useLayoutEffect(() => {
    const pending = pendingCaret.current;
    if (!pending) return;
    pendingCaret.current = null;
    const input = valueInputs.current.get(pending.key);
    if (!input) return;
    input.focus();
    input.setSelectionRange(pending.caret, pending.caret);
  });

  function update(key: string, patch: Partial<EnvRow>) {
    onChange(rows.map((row) => (row.key === key ? { ...row, ...patch } : row)));
  }

  /** The row of this layer that redefines `name`: its value, focused. */
  function focusOverride(name: string) {
    const row = rows.find((r) => r.name.trim() === name);
    if (row) valueInputs.current.get(row.key)?.focus();
  }

  function typeToken(token: string) {
    const row = rows.find((r) => r.key === active) ?? rows[rows.length - 1];
    if (!row) return;
    const input = valueInputs.current.get(row.key);
    const next = insertToken(row.value, token, input?.selectionStart ?? null, input?.selectionEnd ?? null);
    pendingCaret.current = { key: row.key, caret: next.caret };
    update(row.key, { value: next.value });
  }

  const forThis = layer === "run" ? "for this Run" : layer === "project" ? "in this project" : "";
  return (
    <div className="env-ed" data-testid={testId}>
      <div className="env-ed__grid" role="group" aria-label="Environment variables">
        <div className="env-ed__row env-ed__row--head" aria-hidden>
          <span>Name</span>
          <span>Value</span>
          <span />
          <span>From</span>
          <span />
        </div>
        {inherited.map((v) => {
          const isOverridden = overridden.has(v.name);
          return (
            <div
              key={`inherited-${v.name}`}
              className="env-ed__row env-ed__row--inherited"
              data-overridden={isOverridden ? "true" : undefined}
              data-testid={`${testId}-inherited-${v.name}`}
            >
              <TextInput small mono readOnly tabIndex={-1} value={v.name} aria-label={`${v.name} (inherited)`} />
              <TextInput
                small
                mono
                readOnly
                tabIndex={-1}
                value={v.secret ? SECRET_MASK : (v.value ?? "")}
                aria-label={`${v.name} value (inherited)`}
              />
              <span className="env-ed__eye">
                {v.secret && <EyeOff size={12} strokeWidth={1.5} aria-label="Secret" />}
              </span>
              <span className="env-ed__from">{v.layer}</span>
              <span>
                {!disabled && (
                  <IconButton
                    size="sm"
                    icon={Plus}
                    label={isOverridden ? `Edit the override of ${v.name}` : `Override ${v.name} ${forThis}`.trim()}
                    onClick={() => (isOverridden ? focusOverride(v.name) : onChange([...rows, overrideRow(v)]))}
                    data-testid={`${testId}-override-${v.name}`}
                  />
                )}
              </span>
            </div>
          );
        })}
        {rows.map((row, index) => {
          const error = errors.get(row.key);
          return (
            <div key={row.key} className="env-ed__group">
              <div className="env-ed__row" data-testid={`${testId}-row-${index}`}>
                <TextInput
                  small
                  mono
                  value={row.name}
                  placeholder="NAME"
                  spellCheck={false}
                  autoComplete="off"
                  disabled={disabled}
                  invalid={error !== undefined}
                  aria-label="Variable name"
                  onChange={(e) => update(row.key, { name: e.target.value })}
                  data-testid={`${testId}-name-${index}`}
                />
                <TextInput
                  ref={(el) => {
                    if (el) valueInputs.current.set(row.key, el);
                    else valueInputs.current.delete(row.key);
                  }}
                  small
                  mono
                  type={row.secret ? "password" : "text"}
                  value={row.value}
                  placeholder={row.stored && row.secret ? SECRET_MASK : row.stored ? "Type the new value" : "value"}
                  title={row.stored && row.secret ? "Stored secret: leave blank to keep it" : undefined}
                  spellCheck={false}
                  autoComplete={row.secret ? "new-password" : "off"}
                  disabled={disabled}
                  aria-label={`${row.name || "Variable"} value`}
                  onFocus={() => setActive(row.key)}
                  onChange={(e) => update(row.key, { value: e.target.value })}
                  data-testid={`${testId}-value-${index}`}
                />
                <IconButton
                  size="sm"
                  icon={row.secret ? EyeOff : Eye}
                  pressed={row.secret}
                  label={row.secret ? "Secret: never read back" : "Mark as secret"}
                  disabled={disabled}
                  // A stored secret made plain must be retyped (its value is never read
                  // back); made secret again while blank, it keeps the stored value.
                  onClick={() => update(row.key, { secret: !row.secret })}
                  data-testid={`${testId}-secret-${index}`}
                />
                <span className="env-ed__from">{layer}</span>
                <IconButton
                  size="sm"
                  icon={X}
                  label="Remove"
                  disabled={disabled}
                  onClick={() => onChange(rows.filter((r) => r.key !== row.key))}
                  data-testid={`${testId}-remove-${index}`}
                />
              </div>
              {error && (
                <div className="env-ed__err ln-err" role="alert" data-testid={`${testId}-error-${index}`}>
                  {error}
                </div>
              )}
            </div>
          );
        })}
      </div>
      <div className="env-ed__foot">
        <Button
          size="sm"
          tone="ghost"
          icon={Plus}
          disabled={disabled}
          onClick={() => onChange([...rows, blankRow()])}
          data-testid={`${testId}-add`}
        >
          Variable
        </Button>
        <span className="env-ed__tokens">
          <span className="ln-faint">Tokens:</span>
          {ENV_TOKENS.map((token) => (
            <button
              key={token}
              type="button"
              className="d-chip d-chip--mono env-ed__token"
              disabled={disabled || rows.length === 0}
              title={rows.length === 0 ? "Add a variable first" : `Type ${token} at the caret`}
              // Keep the value input focused, with its selection.
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => typeToken(token)}
              data-testid={`${testId}-token-${token.slice(1, -1)}`}
            >
              {token}
            </button>
          ))}
        </span>
      </div>
    </div>
  );
}
