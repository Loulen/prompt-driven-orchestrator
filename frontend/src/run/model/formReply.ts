/**
 * The injected form (CONTEXT.md « Composant injecté », CORE-468): what a person
 * typed becomes a Réponse in readable text, and what blocks the send. Pure; the
 * component only holds the values.
 */

export type FormField =
  | { kind: "text"; name: string; label: string; required: boolean }
  | { kind: "choice"; name: string; label: string; options: readonly string[]; multiple: boolean; required: boolean }
  | { kind: "check"; name: string; label: string; required: boolean };

/** A text field holds a string, a choice the picked options in the field's order, a check a boolean. */
export type FormValue = string | readonly string[] | boolean;
export type FormValues = Readonly<Record<string, FormValue | undefined>>;

/** What every Réponse of a form starts with: the thread tells an answered form by it. */
export const FORM_REPLY_PREFIX = "Form reply:";
const SEPARATOR = " · ";

/** One line: a value never carries a line break into the Réponse. */
function oneLine(s: string): string {
  return s.replace(/\s+/g, " ").trim();
}

function picked(field: Extract<FormField, { kind: "choice" }>, value: FormValue | undefined): string[] {
  const list = Array.isArray(value) ? value : typeof value === "string" && value !== "" ? [value] : [];
  return field.options.filter((o) => list.includes(o));
}

/** The value as read in the Réponse (`""`: nothing was given). */
function shown(field: FormField, value: FormValue | undefined): string {
  switch (field.kind) {
    case "text":
      return typeof value === "string" ? oneLine(value) : "";
    case "choice":
      return picked(field, value).map(oneLine).join(", ");
    case "check":
      return value === true ? "yes" : "no";
  }
}

/**
 * The Réponse text, e.g. « Form reply: env: staging · migration: yes ». A field
 * left empty is left out; a check always reads yes or no; the optional comment
 * ends it. Fields are keyed by their `name`, the agent's own word.
 */
export function formReplyText(fields: readonly FormField[], values: FormValues, comment = ""): string {
  const parts = fields
    .map((f) => ({ f, v: shown(f, values[f.name]) }))
    .filter(({ v }) => v !== "")
    .map(({ f, v }) => `${f.name}: ${v}`);
  const note = oneLine(comment);
  if (note !== "") parts.push(`comment: ${note}`);
  return `${FORM_REPLY_PREFIX} ${parts.join(SEPARATOR)}`.trimEnd();
}

/** The message a required field answers when left empty. */
export const REQUIRED_MESSAGE = "Required";

/**
 * Fields that cannot be sent as they are, by name. A required text or choice
 * must hold something; a required check must be ticked (an agreement).
 */
export function formErrors(fields: readonly FormField[], values: FormValues): Record<string, string> {
  const errors: Record<string, string> = {};
  for (const f of fields) {
    if (!f.required) continue;
    const v = values[f.name];
    const given = f.kind === "check" ? v === true : shown(f, v) !== "";
    if (!given) errors[f.name] = REQUIRED_MESSAGE;
  }
  return errors;
}
