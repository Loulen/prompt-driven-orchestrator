// The Conditions section of the edge detail panel: the `else` toggle and the
// `when:` clause (ADR-0002, ADR-0011) — its AND rows, its « Any of » group
// (CORE-541), and what the panel cannot represent, kept as written.
import { useCallback } from "react";
import { Infinity as Always, ListPlus, Plus } from "lucide-react";
import { Button, EmptyState, Section } from "../../shared/ui/kit";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EditorPipelineDef } from "../model/pipeline";
import {
  OPERATORS,
  decodeWhen,
  encodeWhen,
  splitFieldKey,
  conditionKey,
  inShownOrder,
  type AnyMember,
  type ConditionRow,
  type WhenModel,
} from "../../lib/whenClause";
import { defaultConditionPort } from "../../lib/edgePorts";
import {
  edgeConditionFields,
  isBoolField,
  declaredValueType,
  clampOperator,
  isConditionHeld,
  nextFreeCondition,
  operatorsForField,
  type EdgeConditionField,
} from "../../lib/edgeFields";
import { AnyGroupEditor, ConditionGridHead, ConditionRowEditor, ElseToggle, KeptCondition } from "./EdgeWhenControls";

/**
 * The order each edge's conditions were last shown in, by tab and edge: the
 * clause cannot keep it (it groups the rows by field), and a condition added
 * goes last. Lives as long as the page.
 */
const shownOrders = new Map<string, string[]>();

export function ConditionsSection({
  tabId,
  pipeline,
  edge,
  edgeIndex,
  ports,
  updateEdge,
}: {
  tabId: string;
  pipeline: EditorPipelineDef;
  edge: EdgeDef;
  edgeIndex: number;
  /** The outputs the edge carries (ADR-0073 / #843). */
  ports: string[];
  updateEdge: (index: number, updates: Partial<EdgeDef>) => void;
}) {
  const orderKey = `${tabId}\u0000${edge.source.node}\u0000${edge.target.node}.${edge.target.port}`;
  // The whole clause (CORE-541): the AND rows, the « Any of » group, and what
  // the panel cannot represent, kept as written. A gesture re-encodes the model,
  // never the visible rows alone, so nothing the panel does not show is lost.
  const model = decodeWhen(edge.when, ports);
  const rows = inShownOrder(model.rows, shownOrders.get(orderKey) ?? []);
  // An `else: true` edge is a fallback (fires iff no sibling matched). It and a
  // `when:` predicate are mutually exclusive (ADR-0011), so the panel mirrors the
  // canvas precedence (`editNodeDerivation.ts`): when `else` is set, the edge is
  // treated as a default branch and the predicate editor is suppressed.
  const isElse = edge.else === true;

  const commitModel = useCallback(
    (next: WhenModel, ports: string[]) => {
      shownOrders.set(orderKey, next.rows.map(conditionKey));
      const when = encodeWhen(next, ports);
      // `when:` and `else:` are mutually exclusive (ADR-0011). Authoring a
      // condition on a fallback edge converts it to a guarded edge.
      updateEdge(edgeIndex, when ? { when, else: false } : { when });
    },
    [edgeIndex, orderKey, updateEdge],
  );

  const handleToggleElse = useCallback(
    (next: boolean) => {
      // `else:` and `when:` are mutually exclusive (ADR-0011). Marking an edge as
      // the default branch drops any predicate; un-marking leaves a plain
      // always-fires edge (`else: false` round-trips by absence — the YAML
      // encoder only emits `else` when true).
      updateEdge(edgeIndex, next ? { else: true, when: null } : { else: false });
    },
    [edgeIndex, updateEdge],
  );

  // Each row reads ONE carried output's frontmatter (ADR-0073 §3), so the
  // selectable fields are resolved per row, not once per edge.
  const fieldsFor = (port: string) => edgeConditionFields(pipeline, edge, port);

  // The pair a new row starts on is one no row holds yet: on a held one the
  // clause, a map per field and operator, would lose that row's value.
  const addPort = defaultConditionPort(ports);
  const addFields = fieldsFor(addPort);
  // A key the clause holds as a scalar (kept as written) takes no row: a row
  // there would turn it into a predicate and lose what the author wrote.
  const keptScalars: ConditionRow[] = Object.entries(model.kept)
    .filter(([, value]) => value == null || typeof value !== "object" || Array.isArray(value))
    .flatMap(([key]) => OPERATORS.map((op) => ({ ...splitFieldKey(key, ports), op, value: "" })));
  const held = [...rows, ...keptScalars];
  const free = nextFreeCondition(held, addPort, addFields);
  const commitRows = (next: ConditionRow[]) => commitModel({ ...model, rows: next }, ports);
  const commitAny = (next: AnyMember[] | null) => commitModel({ ...model, rows, any: next }, ports);
  const newRow = (field: string, op: ConditionRow["op"]) =>
    withTypeHint({ port: addPort, field, op, value: defaultValueFor(field, addFields) }, addFields);

  const handleAddCondition = () => {
    if (!free) return;
    commitRows([...rows, newRow(free.field, free.op)]);
  };

  // Each member of `any:` is a clause of its own: two members may read the same
  // field and operator, so a new one starts on the first pair the field admits.
  const memberStart = nextFreeCondition([], addPort, addFields);
  const handleAddGroup = () => {
    if (!memberStart) return;
    commitAny([...(model.any ?? []), { row: newRow(memberStart.field, memberStart.op) }]);
  };
  const handleUpdateMember = (i: number, updates: Partial<ConditionRow>) => {
    commitAny(
      model.any!.map((m, idx) => (idx === i && "row" in m ? { row: updatedRow(m.row, updates, fieldsFor) } : m)),
    );
  };
  // Removing the last member removes the group: an empty `any:` never fires.
  const handleDeleteMember = (i: number) => {
    const next = model.any!.filter((_, idx) => idx !== i);
    commitAny(next.length > 0 ? next : null);
  };
  const handleDeleteKept = (key: string) => {
    const kept = { ...model.kept };
    delete kept[key];
    commitModel({ ...model, rows, kept }, ports);
  };
  const keptEntries = Object.entries(model.kept);
  const conditionCount = rows.length + (model.any ? 1 : 0) + keptEntries.length + (model.opaque !== undefined ? 1 : 0);

  const handleUpdateRow = (i: number, updates: Partial<ConditionRow>) => {
    const next = rows.map((r, idx) => (idx === i ? updatedRow(r, updates, fieldsFor) : r));
    // Two rows on one field and operator would share one value in the clause:
    // a row moved onto a held pair takes another operator of its field, and is
    // left as it was when the field has none left.
    const others = [...rows.filter((_, idx) => idx !== i), ...keptScalars];
    const row = next[i];
    if (isConditionHeld(others, row)) {
      const op = operatorsForField(fieldsFor(row.port), row.field).find(
        (candidate) => !isConditionHeld(others, { ...row, op: candidate }),
      );
      if (!op || updates.op !== undefined) return;
      next[i] = { ...row, op };
    }
    commitRows(next);
  };

  const handleDeleteRow = (i: number) => {
    commitRows(rows.filter((_, idx) => idx !== i));
  };

  // Conditions (CONTEXT.md, « Conditions ») — the `when:` clause. A fallback
  // (else) edge fires iff no sibling (same source output port) matched.
  // Mutually exclusive with a `when:` predicate (ADR-0011), so toggling it on
  // suppresses the predicate editor.
  return (
    <Section title="Conditions" count={isElse ? undefined : conditionCount} flush>
      <div className="ei-pad">
        <ElseToggle isElse={isElse} onToggle={handleToggleElse} />
      </div>
      {isElse ? (
        <div
          className="ei-row ei-meta"
          title="A default edge carries no condition: turn Else off to author a when: predicate"
          data-testid="else-active-note"
        >
          Fires when no sibling edge matched
        </div>
      ) : (
        <div data-testid="when-editor">
          {(rows.length > 0 || model.any?.some((m) => "row" in m)) && <ConditionGridHead />}
          {rows.map((row, i) => (
            <ConditionRowEditor
              key={i}
              row={row}
              ports={ports}
              fields={fieldsFor(row.port)}
              onUpdate={(updates) => handleUpdateRow(i, updates)}
              onDelete={() => handleDeleteRow(i)}
            />
          ))}
          {keptEntries.map(([key, value]) => (
            <KeptCondition
              key={key}
              text={`${key}: ${JSON.stringify(value)}`}
              onDelete={() => handleDeleteKept(key)}
            />
          ))}
          {model.opaque !== undefined && <KeptCondition text={JSON.stringify(model.opaque)} />}
          {model.any && (
            <AnyGroupEditor
              members={model.any}
              ports={ports}
              fieldsFor={fieldsFor}
              canAdd={memberStart != null}
              onAdd={handleAddGroup}
              onUpdate={handleUpdateMember}
              onDeleteMember={handleDeleteMember}
              onDeleteGroup={() => commitAny(null)}
            />
          )}
          {conditionCount === 0 && (
            <div title="No condition: this edge always fires">
              <EmptyState icon={Always} layout="row">
                Always
              </EmptyState>
            </div>
          )}
          {/* Always there, under the last row or under « Always »: never a
              hover-only « + ». Disabled, it says why. */}
          {model.opaque === undefined && (
            <div className="ei-cond-add">
              <span title={free ? undefined : NOTHING_FREE}>
                <Button
                  tone="ghost"
                  size="sm"
                  icon={Plus}
                  disabled={!free}
                  onClick={handleAddCondition}
                  data-testid="add-condition"
                  aria-describedby={free ? undefined : "add-condition-why"}
                >
                  Add condition
                </Button>
              </span>
              {!free && (
                <span className="ei-cond-add__why" id="add-condition-why" data-testid="add-condition-why">
                  {NOTHING_FREE}
                </span>
              )}
              {/* One `any:` per clause: none to add while one is there, even kept as written. */}
              {!model.any && !("any" in model.kept) && (
                <Button
                  tone="ghost"
                  size="sm"
                  icon={ListPlus}
                  disabled={!memberStart}
                  onClick={handleAddGroup}
                  data-testid="add-any-group"
                  title="A group of conditions of which one is enough"
                >
                  Add « Any of »
                </Button>
              )}
            </div>
          )}
        </div>
      )}
    </Section>
  );
}

/** Why « Add condition » is off: every field already holds every operator it admits. */
const NOTHING_FREE = "Every field already has a condition on each of its operators";

/**
 * The type the row's value is written with. A declared field writes its
 * declared type (bool, or string for a string or an enum). Any other field keeps
 * the type its value was read with until its field or its value changes, so
 * editing the operator of `flag: { eq: true }` or `code: { eq: "42" }` does not
 * turn the value into `"true"` or `42`; a new value is inferred from its text.
 */
function withTypeHint(row: ConditionRow, fields: EdgeConditionField[], before?: ConditionRow): ConditionRow {
  const declared = declaredValueType(fields, row.field);
  const unchanged = before !== undefined && before.field === row.field && before.value === row.value;
  return { ...row, valueType: declared ?? (unchanged ? before.valueType : undefined) };
}

/**
 * A row after a gesture. Switching the output re-resolves the schema: the
 * property the row named may not exist on the new port, and keeping it would
 * leave the dropdown showing a field the port does not declare. A field change
 * resets the value, recomputes the bool type hint, and clamps the operator to
 * what the new field admits (#456) — otherwise a `gte` carried over from `iter`
 * would land on a bool.
 */
function updatedRow(
  r: ConditionRow,
  updates: Partial<ConditionRow>,
  fieldsFor: (port: string) => EdgeConditionField[],
): ConditionRow {
  const merged = { ...r, ...updates };
  if (updates.port !== undefined && updates.field === undefined) {
    const portFields = fieldsFor(merged.port);
    if (!portFields.some((f) => f.name === merged.field)) {
      merged.field = portFields[0]?.name ?? "iter";
      merged.value = defaultValueFor(merged.field, portFields);
    }
  }
  const fields = fieldsFor(merged.port);
  return withTypeHint(
    updates.field !== undefined
      ? { ...merged, op: clampOperator(fields, merged.field, merged.op), value: defaultValueFor(merged.field, fields) }
      : merged,
    fields,
    r,
  );
}

function defaultValueFor(field: string, fields: EdgeConditionField[]): string {
  return isBoolField(fields, field) ? "true" : "";
}
