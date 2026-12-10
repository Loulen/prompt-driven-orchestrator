/**
 * The words of a notice of a shared draft (ADR-0088): who or what changed it
 * from outside the canvas, and which fields.
 */

import type { Actor } from "../../shared/generated/Actor";
import type { DraftNotice } from "../../shared/generated/DraftNotice";
import type { DraftParticipant } from "../../shared/generated/DraftParticipant";
import { actorLabel } from "../../shared/lib/actor";

/** The fields named in full; the rest are counted. */
const FIELDS_NAMED = 4;

/** « a, b and c », the fields past {@link FIELDS_NAMED} counted. */
export function fieldsLabel(fields: string[]): string {
  if (fields.length === 0) return "";
  const named = fields.slice(0, FIELDS_NAMED);
  const rest = fields.length - named.length;
  if (rest > 0) return `${named.join(", ")} and ${rest} more`;
  if (named.length === 1) return named[0];
  return `${named.slice(0, -1).join(", ")} and ${named[named.length - 1]}`;
}

function sameActor(a: Actor, b: Actor): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The Actor of this tab's connection among the participants. */
export function myActor(participants: DraftParticipant[], connection: string | null): Actor | null {
  return participants.find((p) => p.connection === connection)?.actor ?? null;
}

/** A notice signed by an Actor: its library assistant's, or a write from the command line. */
type SignedNotice = Exclude<DraftNotice, { kind: "external_edit" }>;

/** Who wrote: « You », or the Actor's name. */
export function writerName(notice: SignedNotice, me: Actor | null): string {
  if (me && sameActor(notice.actor, me)) return "You";
  return notice.display?.name ?? actorLabel(notice.actor);
}

/** Whose library assistant changed the draft: « Your » or « Alice's ». */
export function assistantOwner(notice: SignedNotice, me: Actor | null): string {
  if (me && sameActor(notice.actor, me)) return "Your";
  return `${notice.display?.name ?? actorLabel(notice.actor)}'s`;
}

/** What a field is about: « edge a → b » for « edge a → b removed », « node a »
 *  for « new node a ». */
function subject(field: string): string {
  return field.replace(/^new /, "").replace(/ removed$/, "");
}

/** Whether `later` says where `earlier` now stands: the same element added,
 *  changed or removed since, or a field of a node removed since. */
function supersedes(later: string, earlier: string): boolean {
  if (later === earlier) return false;
  if (subject(later) === subject(earlier)) return true;
  const removedNode = /^node (.+) removed$/.exec(later);
  return removedNode !== null && earlier.endsWith(` of ${removedNode[1]}`);
}

/** `earlier` then `later`, each field once, an element named at its latest:
 *  « edge a → b » then « edge a → b removed » leaves the removal alone. */
function mergeFields(earlier: string[], later: string[]): string[] {
  const kept = earlier.filter((f) => !later.some((l) => supersedes(l, f)));
  return [...kept, ...later.filter((f) => !kept.includes(f))];
}

/**
 * `notices` with `entry` heard. A notice signed by the same Actor, of the same
 * kind, as one already shown takes its place, its fields added: a run of writes
 * from one hand stays one line. A field naming an element where an earlier one
 * did replaces it, so the line never names an edge or a node as it no longer
 * is. A file written outside is a version each time, so each stays its own line.
 */
export function withNotice<E extends { id: number; notice: DraftNotice }>(notices: E[], entry: E): E[] {
  const { notice } = entry;
  if (notice.kind === "external_edit") return [...notices, entry];
  const same = notices.find(
    (e) => e.notice.kind === notice.kind && sameActor((e.notice as SignedNotice).actor, notice.actor),
  );
  if (!same) return [...notices, entry];
  const fields = mergeFields(same.notice.fields, notice.fields);
  return [...notices.filter((e) => e !== same), { ...entry, notice: { ...notice, fields } }];
}
