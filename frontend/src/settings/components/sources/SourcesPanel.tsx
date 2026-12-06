import { useEffect, useMemo, useState } from "react";
import { FolderGit2, KeyRound, MoreHorizontal, RefreshCw, Trash2 } from "lucide-react";
import type { SourceView } from "../../../shared/generated/SourceView";
import { useRefusals } from "../../../shared/authorization/useRefusals";
import type { OperationQuestion } from "../../../shared/authorization/api";
import { Banner, Button, Chip, IconButton, Menu, toast } from "../../../shared/ui/kit";
import { RelativeDate } from "../../../shared/ui/kit/RelativeDate";
import { refreshSource } from "../../../marketplace/api/sources";
import { useSourcesStore } from "../../../marketplace/store/sourcesStore";
import { useInstalledExtensions } from "../../store/useInstalledExtensions";
import RemoveSourceDialog from "./RemoveSourceDialog";
import ReplaceTokenModal from "./ReplaceTokenModal";

const RESOURCE = "extension_source";

/** The Operations the Sources' gestures make, asked once to grey what the caller may not do. */
const SOURCE_QUESTIONS: OperationQuestion[] = [
  { resource: RESOURCE, verb: "create" },
  { resource: RESOURCE, verb: "update" },
  { resource: RESOURCE, verb: "delete" },
  { resource: RESOURCE, verb: { action: "refresh" } },
];

/**
 * The Sources d'extensions as a table: repository, access, how many extensions
 * it publishes, when it was read. An unreadable Source says why in a banner
 * under its row: this is the only place that does (the Marketplace shows the
 * other Sources' extensions and says nothing of it).
 */
export default function SourcesPanel({ active, onAdd }: { active: boolean; onAdd: () => void }) {
  const { sources, error, reload, changed } = useSourcesStore();
  const { extensions } = useInstalledExtensions(active);
  const [replacing, setReplacing] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const questions = useMemo(() => SOURCE_QUESTIONS, []);
  const [create, update, remove, refresh] = useRefusals(questions, active);

  useEffect(() => {
    if (active) void reload();
  }, [active, reload]);

  const readAgain = (source: SourceView) =>
    refreshSource(source.repo).then(
      (read) => {
        toast(read.error ? `${source.repo} could not be read.` : `${source.repo} read.`, read.error ? "error" : "success");
        void changed();
      },
      () => undefined,
    );
  const installedFrom = (repo: string) => (extensions ?? []).filter((item) => item.source === repo).length;

  return (
    <div className="set-extra" data-testid="extension-sources">
      <div className="set-src set-src--head" role="row">
        <span>Repository</span>
        <span>Access</span>
        <span>Extensions</span>
        <span>Read</span>
        <span />
      </div>
      {sources === null && !error && <p className="set-iext__empty">Reading the Sources…</p>}
      {error && <p className="set-iext__empty">{error}</p>}
      {sources?.length === 0 && (
        <p className="set-iext__empty" data-testid="extension-sources-empty">
          No Source yet.{" "}
          <Button size="sm" disabledReason={create} onClick={onAdd}>
            Add a Source…
          </Button>
        </p>
      )}
      {sources?.map((source) => (
        <div key={source.repo} data-testid={`extension-source-${source.repo}`}>
          <div className="set-src" role="row">
            <span className="set-src__repo" title={source.repo}>
              <FolderGit2 size={14} aria-hidden />
              <span className="set-ellipsis">{source.repo}</span>
            </span>
            <span>
              {source.access === "private" ? (
                <Chip icon={KeyRound}>Private</Chip>
              ) : (
                <Chip>Public</Chip>
              )}
            </span>
            <span className="set-src__count">{source.extension_count}</span>
            <span className="set-src__read">
              {source.error ? (
                <span className="set-src__bad">Unreadable</span>
              ) : (
                <RelativeDate at={source.last_read_at} form="long" fallback="Not read yet" />
              )}
            </span>
            <span className="set-iext__acts">
              <Menu
                label={`${source.repo} actions`}
                align="end"
                entries={[
                  { label: "Read again", icon: RefreshCw, disabledReason: refresh, onSelect: () => void readAgain(source) },
                  {
                    label: "Replace the token…",
                    icon: KeyRound,
                    disabledReason: update,
                    onSelect: () => setReplacing(source.repo),
                  },
                  {
                    label: "Remove…",
                    icon: Trash2,
                    danger: true,
                    disabledReason: remove,
                    onSelect: () => setRemoving(source.repo),
                  },
                ]}
                trigger={({ toggle }) => (
                  <IconButton icon={MoreHorizontal} label={`${source.repo} actions`} size="sm" onClick={toggle} />
                )}
              />
            </span>
          </div>
          {source.error && (
            <div className="set-src__note">
              <Banner
                tone="failed"
                title="Could not be read"
                detail={source.error}
                wrap
                actions={
                  source.access === "private" ? (
                    <Button size="sm" icon={KeyRound} disabledReason={update} onClick={() => setReplacing(source.repo)}>
                      Replace the token
                    </Button>
                  ) : (
                    <Button size="sm" icon={RefreshCw} disabledReason={refresh} onClick={() => void readAgain(source)}>
                      Read again
                    </Button>
                  )
                }
              />
            </div>
          )}
          {source.problems.length > 0 && (
            <div className="set-src__note" data-testid={`extension-source-problems-${source.repo}`}>
              <Banner
                tone="awaiting"
                title={`${source.problems.length} release${source.problems.length > 1 ? "s" : ""} could not be understood`}
                detail={source.problems.join("\n")}
                wrap
              />
            </div>
          )}
        </div>
      ))}
      {replacing && (
        <ReplaceTokenModal
          repo={replacing}
          onClose={() => setReplacing(null)}
          onReplaced={(source) => {
            toast(source.error ? "Token replaced, but the Source still cannot be read." : "Token replaced.", source.error ? "error" : "success");
            void changed();
          }}
        />
      )}
      {removing && (
        <RemoveSourceDialog
          repo={removing}
          installed={installedFrom(removing)}
          onClose={() => setRemoving(null)}
          onRemoved={() => {
            toast(`${removing} removed.`, "success");
            void changed();
          }}
        />
      )}
    </div>
  );
}
