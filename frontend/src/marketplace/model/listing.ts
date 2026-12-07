import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import type { PowerLine } from "../../shared/generated/PowerLine";
import type { Powers } from "../../shared/generated/Powers";
import type { VersionView } from "../../shared/generated/VersionView";

export type MarketplaceTab = "installed" | "discover";

/** One listing is one extension of one Source. */
export function listingKey(
  listing: Pick<ExtensionListing, "source" | "id">,
): string {
  return `${listing.source}:${listing.id}`;
}

/** The newest version this instance can install, if any. */
export function newestCompatible(
  listing: ExtensionListing,
): VersionView | undefined {
  return listing.versions.find((version) => version.compatible);
}

export function newest(listing: ExtensionListing): VersionView | undefined {
  return listing.versions[0];
}

/** How many installed extensions have a newer version available. */
export function updatesAvailable(
  listings: readonly ExtensionListing[] | null,
): number {
  return (listings ?? []).filter(
    (listing) => listing.installed?.update_available,
  ).length;
}

/** The reason a listing cannot be installed (its newest version's), if it cannot. */
export function whyNotInstallable(
  listing: ExtensionListing,
): { short: string; reason: string } | null {
  if (newestCompatible(listing)) return null;
  const first = newest(listing)?.incompatibility;
  return first
    ? { short: first.short, reason: first.reason }
    : { short: "No version", reason: "The Source lists no version." };
}

/** The listings the tab and the search show, in the order the daemon gave. */
export function visibleListings(
  listings: readonly ExtensionListing[],
  tab: MarketplaceTab,
  query: string,
): ExtensionListing[] {
  const needle = query.trim().toLowerCase();
  return listings.filter((listing) => {
    if (tab === "installed" && !listing.installed) return false;
    if (!needle) return true;
    return [listing.name, listing.id, listing.description, listing.source].some(
      (text) => text.toLowerCase().includes(needle),
    );
  });
}

/** `2026-12-03T10:00:00Z` -> `2026-12-03`. */
export function publishedDay(at: string | undefined): string | null {
  return at ? at.slice(0, 10) : null;
}

/** The first letter of a name, for its icon. */
export function letterOf(name: string): string {
  return (name.trim().slice(0, 1) || "?").toUpperCase();
}

/** `1.2.3` as numbers, for ordering; `null` when it is not `MAJOR[.MINOR[.PATCH]]` (a suffix after `-` or `+` is ignored). */
export function versionNumbers(
  version: string,
): [number, number, number] | null {
  const match = /^(\d+)(?:\.(\d+))?(?:\.(\d+))?(?:[-+].*)?$/.exec(
    version.trim(),
  );
  return match
    ? [Number(match[1]), Number(match[2] ?? 0), Number(match[3] ?? 0)]
    : null;
}

/** Whether running `to` instead of `from` goes back in time. */
export function isRollBack(from: string, to: string): boolean {
  const a = versionNumbers(from);
  const b = versionNumbers(to);
  if (!a || !b) return false;
  for (let i = 0; i < 3; i += 1) if (a[i] !== b[i]) return b[i] < a[i];
  return false;
}

/** A change of version going on, for the row and the button. */
export interface Changing {
  version: string;
  phase: "downloading" | "starting";
}

/** The change in flight: the daemon's word once it gave one, else what this window just asked. */
export function changingOf(
  listing: ExtensionListing,
  pendingVersion: string | undefined,
): Changing | null {
  const updating = listing.installed?.updating;
  if (updating) return { version: updating.version, phase: updating.phase };
  return pendingVersion
    ? { version: pendingVersion, phase: "downloading" }
    : null;
}

/** `1.3.0 · Downloading…`: the words of a change in flight. */
export function changingLabel(changing: Changing): string {
  return `${changing.version} · ${changing.phase === "starting" ? "Starting…" : "Downloading…"}`;
}

/** What the Administrator is asked to confirm before an installed extension runs another version. */
export interface VersionConfirmation {
  title: string;
  /** The sentence that names what may go wrong. */
  consequence: string;
  /** More lines, under the target. */
  lines: string[];
  /** `1.2.0 → 1.1.4`. */
  target: string;
  action: string;
}

/**
 * The lines of `after` that `before` did not show: what a change of version
 * adds to what the Administrator confirmed, as the daemon's `Powers::beyond`
 * decides it, so the screen asks exactly when the daemon would refuse. A line
 * shown from fewer hooks is new too. No `before` (the running version declared
 * nothing PDO read): every line is new. A `before` that receives every hook
 * (origin `no hook declared`, the daemon's word) already received the hooks
 * `after` declares.
 */
export function powersBeyond(
  after: Powers,
  before: Powers | undefined,
): PowerLine[] {
  if (!before) return after.lines;
  const origins = (line: PowerLine) => line.origin.split(", ");
  const everyHook = before.lines.some(
    (line) => line.origin === "no hook declared",
  );
  const shown = (line: PowerLine) =>
    before.lines.some(
      (b) =>
        b.label === line.label &&
        origins(line).every((o) => origins(b).includes(o)),
    );
  return after.lines.filter(
    (line) => !(everyHook && line.group !== "adds") && !shown(line),
  );
}

/**
 * The confirmation a change to `version` asks, or `null` when it asks none: an
 * update of an ordinary extension that does nothing more is one click (the
 * previous version stays on disk); a roll back, any change to an extension that
 * answers authorization or identity, and a version that does more than the
 * running one name their consequence first.
 */
export function confirmationFor(
  listing: ExtensionListing,
  version: string,
): VersionConfirmation | null {
  const installed = listing.installed;
  if (!installed) return null;
  const back = isRollBack(installed.version, version);
  const rights = installed.answers_rights === true;
  const target = listing.versions.find((v) => v.version === version);
  const more = target ? powersBeyond(target.powers, installed.powers) : [];
  if (!back && !rights && more.length === 0) return null;
  const doesMore = `${version} does more than ${installed.version}:`;
  const lines = [
    ...(rights
      ? ["It decides rights and identity: who is who, who may do what."]
      : []),
    ...(back && rights ? ["Requests are refused during the swap."] : []),
    ...(more.length > 0 && (back || rights) ? [doesMore] : []),
    ...more.map((line) => `${line.label} (${line.origin})`),
  ];
  return {
    title: `${back ? "Roll back" : "Update"} ${listing.name}?`,
    consequence: back
      ? `Content written by ${installed.version} may not read in ${version}.`
      : rights
        ? "Requests are refused during the swap."
        : doesMore,
    lines,
    target: `${installed.version} → ${version}`,
    action: back ? "Roll back" : "Update",
  };
}

/** `12 B`, `3 KB`, `1.4 MB`: what a folder weighs. */
export function sizeLabel(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
