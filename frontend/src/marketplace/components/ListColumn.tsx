import { useEffect, useRef } from "react";
import { FileUp, FolderGit2, MoreHorizontal, Plus, RefreshCw, Search, Store } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { EmptyState, IconButton, Menu, Segmented, TextInput } from "../../shared/ui/kit";
import { listingKey, type Changing, type MarketplaceTab } from "../model/listing";
import type { VersionRefusal } from "../store/versionChangeStore";
import ListRow from "./ListRow";

/** What the list column asks of its surface. */
export interface ListColumnProps {
  listings: ExtensionListing[] | null;
  error: string | null;
  tab: MarketplaceTab;
  onTab: (tab: MarketplaceTab) => void;
  /** Installed extensions with an update available: « Installed · 1 update ». */
  updates: number;
  query: string;
  onQuery: (query: string) => void;
  searchOpen: boolean;
  onSearchOpen: (open: boolean) => void;
  selectedKey: string | null;
  onSelect: (listing: ExtensionListing) => void;
  onInstall: (listing: ExtensionListing) => void;
  onUpdate: (listing: ExtensionListing, version: string) => void;
  /** The change of version in flight, its refusal and the dismissal of it, of one listing. */
  stateOf: (listing: ExtensionListing) => { changing: Changing | null; failure?: VersionRefusal; onDismiss: () => void };
  sourceCount: number;
  onAddSource: () => void;
  onManageSources: () => void;
  onReadAgain: () => void;
  onInstallFromFile: () => void;
  /** The refusals of the gestures the column offers. */
  refusals: { install?: string; update?: string; addSource?: string; refresh?: string };
  hasSettingsPage: (id: string) => boolean;
  onOpenSettings: (id: string) => void;
}

/**
 * The left column: the Installed / Discover switch, the search (shown once the
 * magnifier is clicked, Escape clears and closes it), the ⋯ menu, and the list.
 */
export default function ListColumn(props: ListColumnProps) {
  const { listings, tab, updates, query, searchOpen, refusals } = props;
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (searchOpen) field.current?.focus();
  }, [searchOpen]);
  const closeSearch = () => {
    props.onQuery("");
    props.onSearchOpen(false);
  };
  return (
    <div className="mk-list" data-testid="marketplace-list">
      <div className="mk-list__bar">
        <Segmented
          label="Show"
          size="sm"
          fill
          value={tab}
          onChange={props.onTab}
          items={[
            { value: "installed", label: updates > 0 ? `Installed · ${updates} update${updates > 1 ? "s" : ""}` : "Installed" },
            { value: "discover", label: "Discover" },
          ]}
        />
        <IconButton
          icon={Search}
          label="Search"
          size="sm"
          pressed={searchOpen}
          onClick={() => (searchOpen ? closeSearch() : props.onSearchOpen(true))}
        />
        <Menu
          label="Marketplace actions"
          align="end"
          reasons="tooltip"
          entries={[
            { label: "Add a Source…", icon: Plus, disabledReason: refusals.addSource, onSelect: props.onAddSource },
            { label: "Manage Sources", icon: FolderGit2, hint: String(props.sourceCount), onSelect: props.onManageSources },
            { label: "Read Sources again", icon: RefreshCw, disabledReason: refusals.refresh, onSelect: props.onReadAgain },
            { kind: "separator" },
            { label: "Install from a file…", icon: FileUp, disabledReason: refusals.install, onSelect: props.onInstallFromFile },
          ]}
          trigger={({ toggle }) => (
            <IconButton icon={MoreHorizontal} label="Marketplace actions" size="sm" onClick={toggle} />
          )}
        />
      </div>
      {searchOpen && (
        <div className="mk-list__search">
          <TextInput
            ref={field}
            small
            value={query}
            placeholder="Search extensions"
            aria-label="Search extensions"
            onChange={(event) => props.onQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.preventDefault();
                event.stopPropagation();
                closeSearch();
              }
            }}
          />
        </div>
      )}
      <div className="mk-list__rows" role="listbox" aria-label="Extensions">
        {listings === null ? (
          <p className="mk-list__note">{props.error ?? "Reading the Sources…"}</p>
        ) : listings.length === 0 ? (
          <EmptyState icon={Store}>{empty(tab, query, props.sourceCount)}</EmptyState>
        ) : (
          listings.map((listing) => (
            <ListRow
              key={listingKey(listing)}
              listing={listing}
              selected={listingKey(listing) === props.selectedKey}
              onSelect={() => props.onSelect(listing)}
              onInstall={() => props.onInstall(listing)}
              installRefusal={refusals.install}
              onUpdate={(version) => props.onUpdate(listing, version)}
              updateRefusal={refusals.update}
              {...props.stateOf(listing)}
              hasSettingsPage={props.hasSettingsPage(listing.id)}
              onOpenSettings={() => props.onOpenSettings(listing.id)}
            />
          ))
        )}
      </div>
    </div>
  );
}

function empty(tab: MarketplaceTab, query: string, sources: number): string {
  if (query.trim()) return "No match";
  if (tab === "installed") return "Nothing installed yet";
  return sources === 0 ? "No Source yet" : "Nothing published";
}
