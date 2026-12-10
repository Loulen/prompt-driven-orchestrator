/**
 * The text an interactive diagram prefills the Réponse box with (CORE-469):
 * « About <part>: », in the interface's language. It is only a start: the person completes it and
 * sends it themselves, so nothing leaves on a click.
 */
export function askAboutText(part: string): string {
  return `About ${part.trim().replace(/\s+/g, " ")}: `;
}

/** The box's text once a prefill lands: it replaces an empty box and goes under what the person already wrote. */
export function withPrefill(current: string, prefill: string): string {
  return current.trim() === "" ? prefill : `${current.replace(/\s+$/, "")}\n${prefill}`;
}
