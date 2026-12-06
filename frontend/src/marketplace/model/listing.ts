import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import type { VersionView } from "../../shared/generated/VersionView";

export type MarketplaceTab = "installed" | "discover";

/** One listing is one extension of one Source. */
export function listingKey(listing: Pick<ExtensionListing, "source" | "id">): string {
  return `${listing.source}:${listing.id}`;
}

/** The newest version this instance can install, if any. */
export function newestCompatible(listing: ExtensionListing): VersionView | undefined {
  return listing.versions.find((version) => version.compatible);
}

export function newest(listing: ExtensionListing): VersionView | undefined {
  return listing.versions[0];
}

/** How many installed extensions have a newer version available. */
export function updatesAvailable(listings: readonly ExtensionListing[] | null): number {
  return (listings ?? []).filter((listing) => listing.installed?.update_available).length;
}

/** The reason a listing cannot be installed (its newest version's), if it cannot. */
export function whyNotInstallable(listing: ExtensionListing): { short: string; reason: string } | null {
  if (newestCompatible(listing)) return null;
  const first = newest(listing)?.incompatibility;
  return first ? { short: first.short, reason: first.reason } : { short: "No version", reason: "The Source lists no version." };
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
    return [listing.name, listing.id, listing.description, listing.source].some((text) =>
      text.toLowerCase().includes(needle),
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
