import { useState, type FormEvent } from "react";
import { ChevronDown, ChevronRight, Check as CheckIcon } from "lucide-react";
import { Button, Checkbox, TextArea, TextInput } from "../../../../shared/ui/kit";
import { formErrors, formReplyText, type FormField, type FormValues } from "../../../model/formReply";
import { useInjectedReply } from "./replyContext";
import { useComponentFrame } from "./frame";

/**
 * The injected form (Fo2 Inline row): one row per field, a « Comment ▾ » that
 * opens an optional note, « Submit » sends the values as a Réponse in readable
 * text. A required field left empty is flagged and nothing is sent; a form sent
 * once, or already answered in the thread, is locked.
 */
export default function InjectedForm({
  title,
  fields,
  submitLabel,
}: {
  title?: string;
  fields: readonly FormField[];
  submitLabel?: string;
}) {
  const { send, answered } = useInjectedReply();
  const [values, setValues] = useState<FormValues>({});
  const [comment, setComment] = useState("");
  const [commenting, setCommenting] = useState(false);
  const [flagged, setFlagged] = useState<Record<string, string>>({});
  const [sent, setSent] = useState(false);
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const locked = sent || answered;
  const framed = useComponentFrame() !== null;

  const set = (name: string, value: FormValues[string]) => {
    setValues((v) => ({ ...v, [name]: value }));
    if (flagged[name]) {
      setFlagged((f) => {
        const rest = { ...f };
        delete rest[name];
        return rest;
      });
    }
    setRefusal(null);
  };

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (locked || busy || !send) return;
    const errors = formErrors(fields, values);
    setFlagged(errors);
    if (Object.keys(errors).length > 0) return;
    setBusy(true);
    const refused = await send(formReplyText(fields, values, comment));
    setBusy(false);
    if (refused === null) setSent(true);
    else setRefusal(refused);
  };

  return (
    <form className="inj-form" data-framed={framed ? "" : undefined} data-testid="injected-form" data-state={locked ? "sent" : undefined} onSubmit={(e) => void submit(e)} noValidate>
      {title && !framed && <div className="inj-form__title">{title}</div>}
      <fieldset className="inj-form__fields" disabled={locked || busy}>
        {fields.map((f) => (
          <FieldRow key={f.name} field={f} value={values[f.name]} error={flagged[f.name]} onChange={(v) => set(f.name, v)} />
        ))}
        {commenting && (
          <div className="inj-form__row" data-kind="comment">
            <label className="inj-form__label" htmlFor={`${fields[0]?.name ?? "f"}-comment`}>
              Comment
            </label>
            <TextArea
              id={`${fields[0]?.name ?? "f"}-comment`}
              rows={2}
              value={comment}
              placeholder="Optional"
              onChange={(e) => setComment(e.target.value)}
              data-testid="injected-form-comment"
            />
          </div>
        )}
      </fieldset>
      <div className="inj-form__foot">
        <Button
          tone="ghost"
          icon={commenting ? ChevronDown : ChevronRight}
          aria-expanded={commenting}
          disabled={locked}
          onClick={() => setCommenting((c) => !c)}
          data-testid="injected-form-comment-toggle"
        >
          Comment
        </Button>
        {locked ? (
          <span className="inj-form__done" role="status" data-testid="injected-form-sent">
            <CheckIcon size={14} aria-hidden /> Sent as your reply
          </span>
        ) : (
          <Button
            type="submit"
            tone="primary"
            disabledReason={send ? undefined : "The agent cannot be answered now"}
            pending={busy ? "Sending…" : false}
            data-testid="injected-form-submit"
          >
            {submitLabel || "Submit"}
          </Button>
        )}
      </div>
      {Object.keys(flagged).length > 0 && (
        <p className="inj-form__err" role="alert" data-testid="injected-form-invalid">
          Fill the required fields to send.
        </p>
      )}
      {refusal && (
        <p className="inj-form__err" role="alert" data-testid="injected-form-refused">
          {refusal}
        </p>
      )}
    </form>
  );
}

function FieldRow({
  field,
  value,
  error,
  onChange,
}: {
  field: FormField;
  value: FormValues[string];
  error?: string;
  onChange: (v: FormValues[string]) => void;
}) {
  const id = `inj-${field.name}`;
  const label = (
    <label className="inj-form__label" htmlFor={id}>
      {field.label}
      {field.required && <span aria-hidden="true"> *</span>}
    </label>
  );
  let control;
  switch (field.kind) {
    case "text":
      control = (
        <TextInput
          id={id}
          value={typeof value === "string" ? value : ""}
          invalid={!!error}
          aria-required={field.required || undefined}
          onChange={(e) => onChange(e.target.value)}
        />
      );
      break;
    case "check":
      control = (
        <Checkbox checked={value === true} label={field.label} onChange={onChange}>
          <span>{field.required ? "Yes (required)" : "Yes"}</span>
        </Checkbox>
      );
      break;
    case "choice":
      control = field.multiple ? (
        <div className="inj-form__chips" role="group" aria-labelledby={`${id}-l`}>
          {field.options.map((o) => {
            const list = Array.isArray(value) ? value : [];
            const on = list.includes(o);
            return (
              <button
                key={o}
                type="button"
                className="ri-chip"
                role="checkbox"
                aria-checked={on}
                onClick={() => onChange(on ? list.filter((x) => x !== o) : [...list, o])}
              >
                <span className="ri-chip__label">{o}</span>
              </button>
            );
          })}
        </div>
      ) : (
        <select
          id={id}
          className="d-input"
          value={typeof value === "string" ? value : ""}
          aria-invalid={!!error || undefined}
          aria-required={field.required || undefined}
          onChange={(e) => onChange(e.target.value)}
        >
          <option value="">Choose…</option>
          {field.options.map((o) => (
            <option key={o} value={o}>
              {o}
            </option>
          ))}
        </select>
      );
      break;
  }
  return (
    <div className="inj-form__row" data-invalid={error ? "" : undefined}>
      {field.kind === "choice" && field.multiple ? (
        <span className="inj-form__label" id={`${id}-l`}>
          {field.label}
          {field.required && <span aria-hidden="true"> *</span>}
        </span>
      ) : field.kind === "check" ? (
        <span className="inj-form__label">{field.label}{field.required && <span aria-hidden="true"> *</span>}</span>
      ) : (
        label
      )}
      <div className="inj-form__ctl">
        {control}
        {error && <span className="inj-form__fielderr">{error}</span>}
      </div>
    </div>
  );
}
