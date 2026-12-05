import { useMemo, useState } from "react";
import { Download, FileUp, Lock, MoreHorizontal, RefreshCw, Trash2 } from "lucide-react";
import { IconButton, Menu, StatusIcon, TextTooltip, avatarHue, toast } from "../../../shared/ui/kit";
import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import { useRefusals } from "../../../shared/authorization/useRefusals";
import type { OperationQuestion } from "../../../shared/authorization/api";
import { SettingsIcon } from "../../../shared/ui/brand/AccentIcons";
import { restartExtension } from "../../api/installedExtensions";
import { useInstalledExtensions } from "../../store/useInstalledExtensions";
import Section from "../settingsSurface/Section";
import InstallFromFileModal from "./InstallFromFileModal";
import RemoveExtensionDialog from "./RemoveExtensionDialog";

const RESOURCE = "installed_extension";

/** The Operations the gestures make, asked once to grey what the caller may not do. */
const QUESTIONS: OperationQuestion[] = [
  { resource: RESOURCE, verb: "create" },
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
 * or installed, with its version, its source and its state; install one from a
 * file, restart or remove an installed one. The gestures the caller may not
 * make stay visible, greyed with the reason; a toast closes each gesture.
 */
export default function InstalledSection({
  active,
  pages,
  onOpenPage,
  onOpenExtension,
}: {
  active: boolean;
  /** The settings pages the extensions declare: a cog leads to the one of its row. */
  pages: SettingsPageOf[];
  onOpenPage: (key: string) => void;
  /** The extension's own screen, when it has one (the toast's « Open »). */
  onOpenExtension?: (id: string) => void;
}) {
  const { extensions, error, refresh } = useInstalledExtensions(active);
  const [installing, setInstalling] = useState(false);
  const [removing, setRemoving] = useState<ExtensionView | null>(null);
  const questions = useMemo(() => QUESTIONS, []);
  const [create, restart, remove] = useRefusals(questions, active);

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
              <span className="set-iext__version">{extension.version}</span>
              <span className="set-ellipsis" title={extension.source}>
                {extension.source}
              </span>
              <span className="set-iext__state" data-state={extension.state}>
                <State extension={extension} />
              </span>
              <span className="set-iext__acts">
                {page && (
                  <IconButton
                    icon={SettingsIcon}
                    label={`${extension.name} settings`}
                    size="sm"
                    onClick={() => onOpenPage(page.key)}
                  />
                )}
                {installed && (
                  <Menu
                    label={`${extension.name} actions`}
                    align="end"
                    entries={[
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

function State({ extension }: { extension: ExtensionView }) {
  if (extension.state === "failed") {
    const reason = extension.detail ?? "It stopped.";
    return (
      <TextTooltip text={reason}>
        <span className="set-iext__failed">
          <StatusIcon kind="tone" status="failed" label="Failed" size="sm" />
          Failed
          <span className="set-iext__reason">{reason}</span>
        </span>
      </TextTooltip>
    );
  }
  const starting = extension.state === "starting";
  return (
    <>
      <StatusIcon
        kind="tone"
        status={starting ? "running" : "done"}
        label={starting ? "Starting" : "Running"}
        size="sm"
      />
      {starting ? "Starting" : "Running"}
    </>
  );
}
