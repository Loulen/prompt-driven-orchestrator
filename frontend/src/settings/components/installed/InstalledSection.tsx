import { useEffect, useMemo, useState } from "react";
import { ArrowUpCircle, Download, FileUp, Lock, MoreHorizontal, RefreshCw, ShieldHalf, Store, Trash2 } from "lucide-react";
import { Button, Chip, IconButton, Menu, StatusIcon, TextTooltip, avatarHue, toast } from "../../../shared/ui/kit";
import type { ContractView } from "../../../shared/generated/ContractView";
import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import { useRefusals } from "../../../shared/authorization/useRefusals";
import type { OperationQuestion } from "../../../shared/authorization/api";
import { SettingsIcon } from "../../../shared/ui/brand/AccentIcons";
import { fetchExtensionContract, restartExtension } from "../../api/installedExtensions";
import { useMarketplaceStore } from "../../../marketplace/store/marketplaceStore";
import { useMarketplaceSync } from "../../../marketplace/store/useMarketplaceSync";
import { changingOf, changingLabel, listingKey } from "../../../marketplace/model/listing";
import { useVersionChange } from "../../../marketplace/components/useVersionChange";
import { sourceForm, sourceLabel } from "../../../marketplace/model/source";
import { useInstalledExtensions } from "../../store/useInstalledExtensions";
import Section from "../settingsSurface/Section";
import CapabilitiesModal from "./CapabilitiesModal";
import InstallFromFileModal from "./InstallFromFileModal";
import RemoveExtensionDialog from "./RemoveExtensionDialog";

const RESOURCE = "installed_extension";

/** The Operations the gestures make, asked once to grey what the caller may not do. */
const QUESTIONS: OperationQuestion[] = [
  { resource: RESOURCE, verb: "create" },
  { resource: RESOURCE, verb: "update" },
  { resource: RESOURCE, verb: { action: "restart" } },
  { resource: RESOURCE, verb: "delete" },
];

/** A page of Settings an extension declares, when it has one. */
export interface SettingsPageOf {
  extensionId: string;
  key: string;
}

/**
 * Settings › Extensions › Installed: every extension of the instance, compiled
 * or installed, with its version, its source and its state; read what each
 * will do in PDO (« Capabilities… » in its menu); install one from a file,
 * restart or remove an installed one. The gestures the caller may not
 * make stay visible, greyed with the reason; a toast closes each gesture.
 */
export default function InstalledSection({
  active,
  pages,
  onOpenPage,
  onOpenExtension,
  onOpenMarketplace,
}: {
  active: boolean;
  /** The settings pages the extensions declare: a cog leads to the one of its row. */
  pages: SettingsPageOf[];
  onOpenPage: (key: string) => void;
  /** The extension's own screen, when it has one (the toast's « Open »). */
  onOpenExtension?: (id: string) => void;
  /** « Open in the Marketplace » on a row installed from a Source. */
  onOpenMarketplace?: (selection: { source: string; id: string }) => void;
}) {
  const { extensions, error, refresh } = useInstalledExtensions(active);
  const [installing, setInstalling] = useState(false);
  const [removing, setRemoving] = useState<ExtensionView | null>(null);
  const [reading, setReading] = useState<ExtensionView | null>(null);
  const contract = useContract(active);
  const questions = useMemo(() => QUESTIONS, []);
  const [create, update, restart, remove] = useRefusals(questions, active);
  useMarketplaceSync(active);
  const listings = useMarketplaceStore((state) => state.listings);
  const change = useVersionChange({
    hasScreen: (id) => pages.some((item) => item.extensionId === id),
    open: onOpenExtension,
  });

  const restartIt = (extension: ExtensionView) =>
    restartExtension(extension.id).then(
      () => {
        toast(`${extension.name} restarted.`, "success");
        void refresh();
      },
      () => undefined,
    );

  return (
    <Section
      section={{ id: "installed", label: "Installed", ownPersistence: true }}
      badge={contract && <ContractChip contract={contract} />}
      tools={
        <IconButton
          icon={FileUp}
          label="Install from a file…"
          size="sm"
          disabledReason={create}
          onClick={() => setInstalling(true)}
        />
      }
    >
      <div className="set-extra" data-testid="installed-extensions">
        <div className="set-iext set-iext--head" role="row">
          <span>Extension</span>
          <span>Kind</span>
          <span>Version</span>
          <span>Source</span>
          <span>State</span>
          <span />
        </div>
        {extensions === null && !error && <p className="set-iext__empty">Reading the extensions…</p>}
        {error && <p className="set-iext__empty">{error}</p>}
        {extensions?.map((extension) => {
          const page = pages.find((item) => item.extensionId === extension.id);
          const installed = extension.kind === "installed";
          const published = listings?.find(
            (item) => item.id === extension.id && item.source === extension.source && item.installed,
          );
          const newer = published?.installed?.update_available;
          const changing = published ? changingOf(published, change.pending[listingKey(published)]) : null;
          return (
            <div className="set-iext" role="row" key={extension.id} data-testid={`installed-extension-${extension.id}`}>
              <span className="set-iext__name">
                <span className="set-iext__letter" style={{ ["--av-h" as string]: `var(--av-h${avatarHue(extension.id)})` }} aria-hidden>
                  {extension.name.slice(0, 1).toUpperCase()}
                </span>
                {extension.name}
              </span>
              <span>
                <span className="d-chip">
                  {installed ? <Download size={11} aria-hidden /> : <Lock size={11} aria-hidden />}
                  <span className="d-chip__t">{installed ? "Installed" : "Compiled"}</span>
                </span>
              </span>
              <span className="set-iext__version">
                {extension.version}
                {newer && (
                  <Chip tone="awaiting" icon={ArrowUpCircle} mono title={`Version ${newer} is available`}>
                    {newer}
                  </Chip>
                )}
              </span>
              <span className="set-ellipsis" title={extension.source}>
                {sourceLabel(extension.source)}
              </span>
              <span className="set-iext__state" data-state={extension.state}>
                <State extension={extension} />
              </span>
              <span className="set-iext__acts">
                {published && changing && (
                  <span className="set-iext__changing">
                    <StatusIcon kind="tone" status="running" label={changingLabel(changing)} size="sm" />
                    {changingLabel(changing)}
                  </span>
                )}
                {published && newer && !changing && (
                  <Button
                    size="sm"
                    icon={ArrowUpCircle}
                    data-testid={`installed-update-${extension.id}`}
                    disabledReason={update}
                    onClick={() => change.request(published, newer)}
                  >
                    Update
                  </Button>
                )}
                {page && (
                  <IconButton
                    icon={SettingsIcon}
                    label={`${extension.name} settings`}
                    size="sm"
                    onClick={() => onOpenPage(page.key)}
                  />
                )}
                {(installed || extension.powers) && (
                  <Menu
                    label={`${extension.name} actions`}
                    align="end"
                    entries={[
                      ...(extension.powers
                        ? [{ label: "Capabilities…", icon: ShieldHalf, onSelect: () => setReading(extension) }]
                        : []),
                      ...(onOpenMarketplace && fromSource(extension)
                        ? [
                            {
                              label: "Open in the Marketplace",
                              icon: Store,
                              onSelect: () => onOpenMarketplace({ source: extension.source, id: extension.id }),
                            },
                          ]
                        : []),
                      ...(installed
                        ? [
                            {
                              label: "Restart",
                              icon: RefreshCw,
                              disabledReason: restart,
                              onSelect: () => void restartIt(extension),
                            },
                            {
                              label: "Remove…",
                              icon: Trash2,
                              danger: true,
                              disabledReason: remove,
                              onSelect: () => setRemoving(extension),
                            },
                          ]
                        : []),
                    ]}
                    trigger={({ toggle }) => (
                      <IconButton icon={MoreHorizontal} label={`${extension.name} actions`} size="sm" onClick={toggle} />
                    )}
                  />
                )}
              </span>
            </div>
          );
        })}
      </div>
      {installing && (
        <InstallFromFileModal
          onClose={() => setInstalling(false)}
          onInstalled={(extension) => {
            void refresh();
            const hasScreen = pages.some((item) => item.extensionId === extension.id);
            toast(`${extension.name} ${extension.version} is installed.`, "success", {
              actionLabel: hasScreen && onOpenExtension ? "Open" : undefined,
              onAction: () => onOpenExtension?.(extension.id),
            });
          }}
        />
      )}
      {change.dialog}
      {reading?.powers && (
        <CapabilitiesModal extension={reading} powers={reading.powers} onClose={() => setReading(null)} />
      )}
      {removing && (
        <RemoveExtensionDialog
          extension={removing}
          onClose={() => setRemoving(null)}
          onRemoved={() => {
            void refresh();
            toast(`${removing.name} removed.`, "success");
          }}
        />
      )}
    </Section>
  );
}

/** The instance's Version de contrat, read once the section is shown. */
function useContract(active: boolean): ContractView | null {
  const [contract, setContract] = useState<ContractView | null>(null);
  useEffect(() => {
    if (!active) return;
    let live = true;
    fetchExtensionContract().then(
      (view) => live && setContract(view),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [active]);
  return contract;
}

/** « Extension API 1.0 »: the one number that tells whether an extension runs on this PDO. */
function ContractChip({ contract }: { contract: ContractView }) {
  const major = contract.contract.split(".")[0];
  const text =
    `An extension runs here when it is built for extension API ${major} and a minor of ${contract.contract} or below` +
    (Number(major) > contract.oldest_major ? `; the previous major still runs during the transition.` : ".");
  return (
    <TextTooltip text={text}>
      <span className="d-chip" data-testid="extension-contract">
        <span className="d-chip__t">Extension API {contract.contract}</span>
      </span>
    </TextTooltip>
  );
}

/** Whether the extension was installed from a Source (its `source` is a repository or the address of an index). */
function fromSource(extension: ExtensionView): boolean {
  return extension.kind === "installed" && ["repository", "address"].includes(sourceForm(extension.source));
}

/** « in 2 s », or « in under a second »: the wait before the next try. */
function nextTry(ms: number): string {
  const seconds = Math.round(ms / 1000);
  return seconds < 1 ? "in under a second" : `in ${seconds} s`;
}

/**
 * Where the process stands: running, starting, restarting after a crash (which
 * crash, the exit and the next try in a tooltip), or stopped (after too many
 * crashes, `Restart` in the row's menu tries again).
 */
function State({ extension }: { extension: ExtensionView }) {
  const { restart } = extension;
  if (extension.state === "restarting" && restart) {
    const next = restart.next_try_in_ms === undefined ? "" : ` Next try ${nextTry(restart.next_try_in_ms)}.`;
    const label = `Restarting (${restart.attempt} of ${restart.max})`;
    return (
      <TextTooltip text={`${extension.detail ?? "The process stopped."}${next}`}>
        <span className="set-iext__restarting">
          <StatusIcon kind="tone" status="awaiting" label={label} size="sm" />
          {label}
        </span>
      </TextTooltip>
    );
  }
  if (extension.state === "failed") {
    const reason = extension.detail ?? "It stopped.";
    const label = restart ? `Stopped after ${restart.attempt} crashes` : "Failed";
    return (
      <TextTooltip text={reason}>
        <span className="set-iext__failed">
          <StatusIcon kind="tone" status="failed" label={label} size="sm" />
          {label}
          <span className="set-iext__reason">{reason}</span>
        </span>
      </TextTooltip>
    );
  }
  const starting = extension.state === "starting" || extension.state === "restarting";
  return (
    <>
      <StatusIcon
        kind="tone"
        status={starting ? "running" : "done"}
        label={starting ? "Starting…" : "Running"}
        size="sm"
      />
      {starting ? "Starting…" : "Running"}
    </>
  );
}
