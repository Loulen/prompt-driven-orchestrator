import { artifactUrl } from "../../api/artifacts";
import type { FileInfo } from "../../api/nodes";
import ZoomButton from "./ZoomButton";

const fileName = (path: string) => path.split("/").pop() ?? "";

/** The images of an `image` / `image_list` port: one at a time, the one at `fileIndex`. */
export default function ImageBody({
  runId,
  files,
  filesLoading,
  fileIndex,
  onZoom,
}: {
  runId: string;
  files: FileInfo[];
  filesLoading: boolean;
  fileIndex: number;
  onZoom: (images: string[], index: number) => void;
}) {
  const existingFiles = files.filter((f) => f.exists);

  if (filesLoading) {
    return (
      <span className="art__state">
        Loading...
      </span>
    );
  }

  if (existingFiles.length === 0) {
    return (
      <span className="art__state">
        No image files yet.
      </span>
    );
  }

  const currentIdx = existingFiles[fileIndex] ? fileIndex : 0;
  const current = existingFiles[currentIdx];
  if (!current) return null;

  return (
    <div className="flex flex-col items-center gap-2" data-testid="image-viewer">
      <ZoomButton
        name={fileName(current.path)}
        className="max-w-full"
        onClick={() =>
          onZoom(
            existingFiles.map((f) => artifactUrl(runId, f.path)),
            currentIdx,
          )
        }
      >
        {/* A new <img> per file: a reused one keeps the previous image until the next has loaded. */}
        <img
          key={current.path}
          src={artifactUrl(runId, current.path)}
          alt={fileName(current.path)}
          className="block max-h-[calc(60vh/var(--app-zoom,1))] max-w-full border border-line object-contain transition-opacity hover:opacity-90"
          data-testid="image-viewer-img"
        />
      </ZoomButton>
      <span className="art__cap">
        {fileName(current.path)}
      </span>
    </div>
  );
}
