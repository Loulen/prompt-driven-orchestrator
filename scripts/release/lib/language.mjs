// The language rules of a CHANGELOG entry, the same as `crates/tidy/tests/changelog.rs`
// checks in `make test`: the binary embeds the CHANGELOG for "What's new", read in the
// UI. English ASCII, no ticket id (`CORE-158`), no issue number (`#12`), and no ADR draft
// (`draft-<slug>`): the release numbers it, and its `ADR-NNNN` would be a ticket id. The
// bump checks them again, for a fragment that reached `main` without `make test`.

// Standard names share the shape of a ticket id: `UTF-8`, `SHA-256`...
const STANDARD_NAMES = ["UTF", "SHA", "ISO", "RFC", "HTTP", "TLS"];
const FRENCH = ["é", "è", "ê", "à", "â", "ç", "«", "»"];
const words = (line) => line.split(/[^A-Za-z0-9-]+/);

/** The first word of `line` shaped like a ticket id, standard names aside. */
export function citesTicket(line) {
  return words(line).find((word) => {
    const [prefix, ...rest] = word.split("-");
    const number = rest.join("-");
    return !STANDARD_NAMES.includes(prefix) && /^[A-Z]{2,}$/.test(prefix) && /^\d+$/.test(number);
  });
}

/** A `#` followed by a digit, except an HTML entity (`&#39;`). */
export const citesIssue = (line) => /(^|[^&])#\d/.test(line);

/** The first ADR draft cited by `line`: `draft-<slug>`. */
export const citesDraft = (line) => words(line).find((word) => /^draft-[a-z0-9]/.test(word));

/** The faults of `text`, the lines of `file` from `first` (0-based) on: one message each, with the fix. */
export function languageFaults(file, text, first = 0) {
  const faults = [];
  text.split("\n").forEach((line, n) => {
    const at = `${file} line ${first + n + 1}`;
    const id = citesTicket(line);
    if (id) faults.push(`${at}: ticket id ${id}: describe the change in the user's terms, without the ticket id`);
    if (citesIssue(line)) faults.push(`${at}: issue number: drop the issue number`);
    const draft = citesDraft(line);
    if (draft) faults.push(`${at}: ADR draft ${draft}: the release numbers it, cite no ADR in the entry`);
    const c = [...line].find((ch) => FRENCH.includes(ch));
    if (c) faults.push(`${at}: not English (${c}): write it in English ASCII${"«»".includes(c) ? ', for quotes use "..." instead of « »' : ""}`);
  });
  return faults;
}
