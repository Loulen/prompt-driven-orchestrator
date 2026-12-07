import { useEffect, useMemo, useState } from "react";
import { Store } from "lucide-react";
import FullWindowShell, { type ShellDrawer } from "../../shared/ui/FullWindowShell";
import { EmptyState, toast } from "../../shared/ui/kit";
import { useRefusals } from "../../shared/authorization/useRefusals";
import type { OperationQuestion } from "../../shared/authorization/api";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import type { ExtensionView } from "../../shared/generated/ExtensionView";
import { useSettingsPages } from "../../shared/extensions/catalogue";
import type { SettingsPosition } from "../../settings/components/settingsSurface/surfaceProps";
import AddSourceModal from "../../settings/components/sources/AddSourceModal";
import SourcesPanel from "../../settings/components/sources/SourcesPanel";
import InstallFromFileModal from "../../settings/components/installed/InstallFromFileModal";
import RemoveExtensionDialog from "../../settings/components/installed/RemoveExtensionDialog";
import { refreshSources } from "../api/sources";
import { changingOf, listingKey, updatesAvailable, visibleListings, type MarketplaceTab } from "../model/listing";
import { sourceLabel } from "../model/source";
import { useMarketplaceStore } from "../store/marketplaceStore";
import { useSourcesStore } from "../store/sourcesStore";
import { useOpenExtensionScreen } from "../store/useOpenExtensionScreen";
import DetailPane from "./DetailPane";
import InstallModal from "./InstallModal";
import ListColumn from "./ListColumn";
import PurgeDataDialog from "./PurgeDataDialog";
import { useVersionChange } from "./useVersionChange";

const QUESTIONS: OperationQuestion[] = [
  { resource: "installed_extension", verb: "create" },
  { resource: "installed_extension", verb: "update" },
  { resource: "installed_extension", verb: "delete" },
  { resource: "installed_extension", verb: { action: "purge" } },
  { resource: "extension_source", verb: "create" },
  { resource: "extension_source", verb: { action: "refresh" } },
];

const DRAWER_WIDTH = "w-[min(640px,calc(90vw/var(--app-zoom,1)))]";

interface Props {
  open: boolean;
  onClose: () => void;
  /** The extension to land on (« Open in the Marketplace »): its Source and id. */
  initialSelection?: { source: string; id: string };
  /** The cog of an installed extension: its page of Settings. */
  onOpenSettings: (position: SettingsPosition) => void;
}

/**
 * The Marketplace (CORE-456): what the Sources publish, as a full-window
 * surface laid out like VS Code's extensions view, the list on the left and
 * the selected extension on the right. It lives only while open, so it opens
 * on Discover with nothing searched.
 */
export default function MarketplaceSurface({ open, ...rest }: Props) {
  if (!open) return null;
  return <Surface {...rest} />;
}

function Surface({ onClose, initialSelection, onOpenSettings }: Omit<Props, "open">) {
  const { listings, error, reload } = useMarketplaceStore();
  const { sources, reload: reloadSources, changed } = useSourcesStore();
  const settingsPages = useSettingsPages();
  const screens = useOpenExtensionScreen(onClose);
  const [create, update, remove, purge, addSource, refresh] = useRefusals(useMemo(() => QUESTIONS, []), true);
  const change = useVersionChange({ hasScreen: screens.hasScreen, open: screens.open });

  const initial = listings?.find(
    (l) => l.source === initialSelection?.source && l.id === initialSelection?.id,
  );
  const [tab, setTab] = useState<MarketplaceTab>(initial?.installed ? "installed" : "discover");
  const [query, setQuery] = useState("");
  const [searchOpen, setSearchOpen] = useState(false);
  const [picked, setPicked] = useState<string | null>(initial ? listingKey(initial) : null);
  const [installing, setInstalling] = useState<ExtensionListing | null>(null);
  const [adding, setAdding] = useState(false);
  const [fromFile, setFromFile] = useState(false);
  const [managing, setManaging] = useState(false);
  const [removing, setRemoving] = useState<ExtensionListing | null>(null);
  const [purging, setPurging] = useState<ExtensionListing | null>(null);

  useEffect(() => {
    void reload();
    void reloadSources();
  }, [reload, reloadSources]);

  const visible = useMemo(() => visibleListings(listings ?? [], tab, query), [listings, tab, query]);
  const selected = visible.find((l) => listingKey(l) === picked) ?? visible[0] ?? null;
  const pageOf = (id: string) => settingsPages.find((p) => p.extension.id === id);
  const openSettings = (id: string) => {
    const page = pageOf(id);
    onOpenSettings({ category: (page ? page.key : "extensions") as SettingsPosition["category"] });
  };
  const siblings = selected
    ? selected.siblings.flatMap((s) => (listings ?? []).filter((l) => l.source === selected.source && l.id === s.id))
    : [];

  const installed = (extension: ExtensionView) => {
    void reload();
    toast(`${extension.name} ${extension.version} is installed.`, "success", {
      actionLabel: screens.hasScreen(extension.id) ? "Open" : undefined,
      onAction: () => screens.open(extension.id),
    });
  };
  /** What a row or the detail shows of the version change of `l`. */
  const stateOf = (l: ExtensionListing) => ({
    changing: changingOf(l, change.pending[listingKey(l)]),
    failure: change.refusals[listingKey(l)],
    onDismiss: () => change.dismiss(listingKey(l)),
  });
  const readAgain = () =>
    refreshSources().then(
      () => {
        toast("Sources read again.", "success");
        void changed();
      },
      () => undefined,
    );

  const drawer: ShellDrawer | null = managing
    ? {
        title: "Sources",
        escHint: "Esc returns to the Marketplace",
        widthClassName: DRAWER_WIDTH,
        testId: "marketplace-sources-drawer",
        onClose: () => setManaging(false),
        content: <SourcesPanel active onAdd={() => setAdding(true)} />,
      }
    : null;

  return (
    <>
      <FullWindowShell
        title="Marketplace"
        titleIcon={<Store size={16} strokeWidth={1.5} aria-hidden />}
        testId="marketplace-surface"
        closeLabel="Close Marketplace"
        onClose={onClose}
        onEscape={() => (managing ? setManaging(false) : onClose())}
        drawer={drawer}
        mainClassName="mk-main"
      >
        <ListColumn
          listings={listings === null ? null : visible}
          error={error}
          tab={tab}
          onTab={setTab}
          updates={updatesAvailable(listings)}
          query={query}
          onQuery={setQuery}
          searchOpen={searchOpen}
          onSearchOpen={setSearchOpen}
          selectedKey={selected ? listingKey(selected) : null}
          onSelect={(l) => setPicked(listingKey(l))}
          onInstall={(l) => {
            setPicked(listingKey(l));
            setInstalling(l);
          }}
          sourceCount={sources?.length ?? 0}
          onAddSource={() => setAdding(true)}
          onManageSources={() => setManaging(true)}
          onReadAgain={() => void readAgain()}
          onInstallFromFile={() => setFromFile(true)}
          refusals={{ install: create, update, addSource, refresh }}
          onUpdate={(l, version) => {
            setPicked(listingKey(l));
            change.request(l, version);
          }}
          stateOf={stateOf}
          hasSettingsPage={(id) => pageOf(id) !== undefined}
          onOpenSettings={openSettings}
        />
        <div className="mk-pane">
          {selected ? (
            <DetailPane
              key={listingKey(selected)}
              listing={selected}
              siblings={siblings}
              onSelectSibling={(l) => {
                setPicked(listingKey(l));
                setTab("discover");
              }}
              onInstall={() => setInstalling(selected)}
              installRefusal={create}
              onChangeVersion={(version) => change.request(selected, version)}
              onRemove={() => setRemoving(selected)}
              onPurge={() => setPurging(selected)}
              refusals={{ update, remove, purge }}
              {...stateOf(selected)}
              hasSettingsPage={pageOf(selected.id) !== undefined}
              onOpenSettings={() => openSettings(selected.id)}
            />
          ) : (
            <EmptyState icon={Store}>Select an extension</EmptyState>
          )}
        </div>
      </FullWindowShell>
      {installing && (
        <InstallModal
          listing={installing}
          refusal={create}
          onClose={() => setInstalling(null)}
          onInstalled={installed}
        />
      )}
      {adding && (
        <AddSourceModal
          onClose={() => setAdding(false)}
          onAdded={(source) => {
            toast(source.error ? `${sourceLabel(source.repo)} added, but it could not be read.` : `${sourceLabel(source.repo)} added.`, source.error ? "error" : "success");
            void changed();
          }}
        />
      )}
      {change.dialog}
      {removing && (
        <RemoveExtensionDialog
          extension={{ id: removing.id, name: removing.name, answers_rights: removing.installed?.answers_rights }}
          onClose={() => setRemoving(null)}
          onRemoved={() => {
            void reload();
            toast(`${removing.name} removed. Its data is kept.`, "success");
          }}
        />
      )}
      {purging?.kept_data && (
        <PurgeDataDialog
          id={purging.id}
          name={purging.name}
          kept={purging.kept_data}
          onClose={() => setPurging(null)}
          onPurged={() => {
            void reload();
            toast(`${purging.name}'s data is deleted.`, "success");
          }}
        />
      )}
      {fromFile && <InstallFromFileModal onClose={() => setFromFile(false)} onInstalled={installed} />}
    </>
  );
}
