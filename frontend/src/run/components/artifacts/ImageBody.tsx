import { artifactUrl } from "../../api/artifacts";
import type { FileInfo } from "../../api/nodes";
import type { PortType } from "../../../shared/generated/PortType";
import ZoomButton from "./ZoomButton";

const fileName = (path: string) => path.split("/").pop() ?? "";

/** The images of an `image` / `image_list` port: one at a time, or the gallery. */
export default function ImageBody({
  runId,
  files,
  filesLoading,
  fileIndex,
  portType,
  onZoom,
}: {
  runId: string;
  files: FileInfo[];
  filesLoading: boolean;
  fileIndex: number;
  portType: PortType;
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

  if (portType === "image_list") {
    return (
      <div className="flex flex-col gap-3" data-testid="image-gallery">
        {existingFiles.map((f, i) => (
          <div key={f.path} className="flex flex-col gap-1">
            <ZoomButton
              name={fileName(f.path)}
              className="w-full"
              onClick={() =>
                onZoom(
                  existingFiles.map((ef) => artifactUrl(runId, ef.path)),
                  i,
                )
              }
            >
              <img
                src={artifactUrl(runId, f.path)}
                alt={fileName(f.path)}
                className="block max-h-[calc(60vh/var(--app-zoom,1))] w-full border border-line object-contain transition-opacity hover:opacity-90"
                data-testid={`gallery-image-${i}`}
              />
            </ZoomButton>
            <span className="art__cap">
              {fileName(f.path)}
            </span>
          </div>
        ))}
      </div>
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
        <img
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
