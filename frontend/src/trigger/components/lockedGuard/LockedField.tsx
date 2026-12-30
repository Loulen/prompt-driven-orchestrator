import { Lock } from "lucide-react";
import { TextInput } from "../../../shared/ui/kit";

interface Props {
  id?: string;
  value: string;
  /** The whole value, when `value` is shortened. */
  title?: string;
  label: string;
  placeholder?: string;
  testId: string;
}

/** A value the caller may read, not change (ACD-717): greyed, a lock at its end. */
export default function LockedField({ id, value, title, label, placeholder, testId }: Props) {
  return (
    <span className="tg-locked__field">
      <TextInput
        mono
        readOnly
        id={id}
        className="tg-locked__input"
        aria-label={label}
        placeholder={placeholder}
        title={title || value || undefined}
        value={value}
        data-testid={testId}
      />
      <Lock size={12} strokeWidth={1.5} aria-hidden className="tg-locked__ic" />
    </span>
  );
}
