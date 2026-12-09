import { avatarHue } from "../../shared/ui/kit";
import { letterOf } from "../model/listing";

/** The icon of an extension: its first letter on the hue of its id. */
export default function LetterIcon({ id, name, size = "md" }: { id: string; name: string; size?: "sm" | "md" | "lg" }) {
  return (
    <span
      className={`mk-letter mk-letter--${size}`}
      style={{ ["--av-h" as string]: `var(--av-h${avatarHue(id)})` }}
      aria-hidden
    >
      {letterOf(name)}
    </span>
  );
}
