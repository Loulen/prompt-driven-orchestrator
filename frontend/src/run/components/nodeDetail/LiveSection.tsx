import { useState } from "react";
import { ArrowUpRight, Download, FileText } from "lucide-react";
import { PORT_ICON } from "./portIcon";
import { IconButton, Section, Tooltip } from "../../../shared/ui/kit";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import type { FileInfo } from "../../api/nodes";
import { artifactDownloadUrl, artifactUrl, portZipUrl } from "../../api/artifacts";
import Viewer from "../../../shared/ui/Viewer";
import { imageVisuals } from "../../../shared/ui/visual";
import { formatSize, isImageFile, isNotShippedNote } from "../../model/nodeDetailFormat";
import FileChip from "./FileChip";
import { liveDisplayPath, newestUpdate } from "../../model/liveArtifacts";
import FrontmatterView from "../artifacts/FrontmatterView";
import { openFromAnywhere } from "./openFromAnywhere";
import { RelativeDate } from "../../../shared/ui/kit/RelativeDate";

/**
 * ADR-0089: the live artifacts of the iteration on screen, polled with the I/O
 * while the node works, one card each under the Outputs — the same card as an
 * Output (CORE-178), without a verdict edge — a live dot before it,
 * declared ones first (« not produced » until the agent publishes them), then
 * the ones it published freely. The frontmatter reads as in the viewer (a
 * value copies, a cut one unfolds); a field that misses the declared schema is
 * amber, its rule on hover. Nothing here is a verdict: a live artifact is never
 * checked. A produced card opens from anywhere on it.
 */
export default function LiveSection({
  live,
  runId,
  onOpen,
  onOpenNote,
}: {
  live: LiveArtifactIO[];
  runId: string;
  onOpen: (artifact: LiveArtifactIO) => void;
  /** CORE-545: opens a note of a file kept on the Runner in PDO's viewer. */
  onOpenNote?: (artifactName: string, file: FileInfo) => void;
}) {
  const newest = newestUpdate(live);
  return (
    <div data-testid="live-section">
      <Section
        title="Live artifacts"
        count={live.length}
        flush
        aside={
          newest && (
            <span className="font-mono text-2xs text-text-3" data-testid="live-updated">
              updated <RelativeDate at={newest} form="long" fallback={newest} />
            </span>
          )
        }
      >
        <div className="ri-ports">
          {live.map((artifact) => (
            <LiveRow
              key={`${artifact.declared ? "d" : "f"}:${artifact.name}`}
              artifact={artifact}
              runId={runId}
              onOpen={() => onOpen(artifact)}
              onOpenNote={onOpenNote && ((file) => onOpenNote(artifact.name, file))}
            />
          ))}
        </div>
      </Section>
    </div>
  );
}

function LiveRow({
  artifact,
  runId,
  onOpen,
  onOpenNote,
}: {
  artifact: LiveArtifactIO;
  runId: string;
  onOpen: () => void;
  onOpenNote?: (file: FileInfo) => void;
}) {
  const [viewer, setViewer] = useState<{ images: string[]; index: number } | null>(null);
  // #796: a file older than this execution is a previous one's, not this
  // node's live work.
  const present = artifact.files.filter((f) => f.exists && !f.inherited);
  const produced = present.length > 0;
  // CORE-545: a file too large to cross a provided Runner's link stayed
  // there; the note shipped in its place says so, apart from the files.
  const notShipped = present.filter((f) => isNotShippedNote(f.path));
  const current = notShipped.length > 0 ? present.filter((f) => !isNotShippedNote(f.path)) : present;
  const isFolder = artifact.path.endsWith("/");
  const images = current.filter((f) => isImageFile(f.path));
  const single: FileInfo | undefined = !isFolder ? current[0] : undefined;
  const totalSize = current.reduce((sum, f) => sum + (f.size ?? 0), 0);
  const frontmatter = single?.frontmatter ?? null;

  let subline = liveDisplayPath(artifact.path);
  if (isFolder && current.length > 0) {
    const count = current.length;
    const noun = images.length === count ? "image" : "file";
    const counted = `${count} ${noun}${count === 1 ? "" : "s"}`;
    // A folder of files names them, as a `files` output does.
    subline =
      artifact.port_type === "files"
        ? `${counted} · ${current.map((f) => f.path.split("/").pop() ?? f.path).join(", ")}`
        : `${subline} · ${counted}`;
  }
  // A single file downloads as itself, a folder as its zip.
  let downloadHref: string | null = null;
  if (single) downloadHref = artifactDownloadUrl(runId, single.path);
  else if (isFolder) downloadHref = portZipUrl(runId, artifact.path.replace(/\/$/, ""));

  if (!produced) {
    return (
      <div
        data-testid="live-row"
        data-live={artifact.name}
        data-produced="false"
        data-pending
        className="ri-port ri-port--card"
        title={`${artifact.name} · not produced`}
      >
        <div className="ri-port__line">
          <span className="ri-dot" aria-hidden />
          <span className="ri-port__name">{artifact.name}</span>
          <span className="ri-port__where" data-testid="live-not-produced">
            not produced
          </span>
        </div>
      </div>
    );
  }

  // The same icon as an output of that type.
  const Icon = PORT_ICON[artifact.port_type] ?? FileText;
  return (
    <div
      data-testid="live-row"
      data-live={artifact.name}
      data-produced="true"
      data-open
      className="ri-port ri-port--card"
      onClick={openFromAnywhere(onOpen)}
    >
      <div className="ri-port__line">
        <span className="ri-dot" data-live aria-label="live" role="img" />
        <Icon size={14} strokeWidth={1.5} className="ri-port__ic" aria-label={artifact.port_type} role="img" />
        <button
          type="button"
          onClick={onOpen}
          aria-label={`Open ${artifact.name}`}
          data-testid="live-row-open"
          className="ri-port__name"
        >
          {artifact.name}
        </button>
        {/* As on an output: every type but markdown names itself next to the name. */}
        {artifact.port_type !== "markdown" && (
          <span className="d-chip d-chip--mono" data-testid="live-type-badge">
            {artifact.port_type}
          </span>
        )}
        {!artifact.declared && (
          <span className="d-chip d-chip--mono" title="Published by the node without being declared" data-testid="live-free-badge">
            free
          </span>
        )}
        <span className="ri-port__where" title={`${artifact.name} · ${artifact.path}`}>
          {subline}
        </span>
        {totalSize > 0 && <span className="ri-port__size">{formatSize(totalSize)}</span>}
        <span className="ri-port__tools">
          {downloadHref && (
            <Tooltip label="Download">
              <a
                href={downloadHref}
                download
                className="d-icon d-icon--sm"
                aria-label={`Download ${artifact.name}`}
                data-testid="live-download"
              >
                <Download size={12} strokeWidth={1.5} aria-hidden />
              </a>
            </Tooltip>
          )}
          <IconButton icon={ArrowUpRight} size="sm" label={`Open ${artifact.name}`} onClick={onOpen} />
        </span>
      </div>

      {(frontmatter || artifact.schema_warnings.length > 0) && (
        <div className="ri-port__fm">
          <FrontmatterView
            values={frontmatter ?? {}}
            warnings={artifact.schema_warnings}
            layout="rows"
            testId="live-frontmatter"
            fieldTestId="live-tag"
            warningTestId="live-tag-warning"
          />
        </div>
      )}

      {notShipped.length > 0 && (
        <div className="ri-port__sub" data-testid="live-not-shipped">
          <span className="d-caps">Stayed on the Runner</span>
          {notShipped.map((f) => (
            <FileChip key={f.path} file={f} href={artifactUrl(runId, f.path)} onOpen={onOpenNote} testId="not-shipped-chip" />
          ))}
        </div>
      )}

      {images.length > 0 && (
        <div className="ri-thumbs" data-testid="live-thumbnails">
          {images.slice(0, 4).map((f, i) => (
            <button
              key={f.path}
              type="button"
              className="ri-thumb"
              title={f.path.split("/").pop() ?? ""}
              onClick={() => setViewer({ images: images.map((im) => artifactUrl(runId, im.path)), index: i })}
            >
              <img src={artifactUrl(runId, f.path)} alt={f.path.split("/").pop() ?? ""} />
            </button>
          ))}
          {images.length > 4 && <span className="self-center font-mono text-xs text-text-3">+{images.length - 4}</span>}
        </div>
      )}
      {viewer && <Viewer visuals={imageVisuals(viewer.images)} index={viewer.index} onClose={() => setViewer(null)} />}
    </div>
  );
}
