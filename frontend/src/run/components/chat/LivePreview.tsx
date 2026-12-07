import { useEffect, useMemo, useState } from "react";
import Markdown from "react-markdown";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../shared/markdown/plugins";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { fetchArtifact } from "../../api/artifacts";
import { stripFrontmatter } from "../../model/frontmatter";
import { liveFileLabel, producedFiles, writtenAt } from "../../model/chatWork";
import { splitInjectedBlocks } from "../../model/injectedBlocks";
import ComponentFrame from "./ComponentFrame";
import { blockHead, injectedLibrary } from "./injected/catalog";
import MessageBody from "./injected/MessageBody";
import { Renderer } from "@openuidev/react-lang";

/**
 * A live artifact in the thread (CORE-462, single frame CORE-482): one frame
 * whose header holds the kind, the caption, the file, a « live » mark and the
 * time of the write, then Expand, which opens the enlarged panel. An artifact
 * that is one component of the catalogue shows it whole, its tools in the
 * header and no frame of its own; any other markdown shows its text, cut; any
 * other type shows its header, Expand reaching the rest.
 */
export default function LivePreview({
  runId,
  artifact,
  onExpand,
}: {
  runId: string;
  artifact: LiveArtifactIO;
  onExpand: (artifact: LiveArtifactIO) => void;
}) {
  const file = producedFiles(artifact)[0];
  const markdown = artifact.port_type === "markdown" && !!file;
  const text = useArtifactText(runId, markdown ? file.path : null, artifact.updated_at);
  const body = text === null ? null : stripFrontmatter(text);
  const segments = useMemo(() => (body === null ? [] : splitInjectedBlocks(body)), [body]);
  // A component alone in its file: the frame is the component's.
  const only = segments.length === 1 && segments[0].kind === "block" ? segments[0].source : null;
  const head = useMemo(() => (only ? blockHead(only) : null), [only]);
  const anyBlock = segments.some((s) => s.kind === "block");
  return (
    <ComponentFrame
      kind={head?.kind}
      title={head?.title ?? artifact.name}
      file={file ? liveFileLabel(file.path) : undefined}
      live
      time={writtenAt(artifact.updated_at)}
      onExpand={() => onExpand(artifact)}
      cut={!head}
      testId="chat-live-preview"
      dataLive={artifact.name}
    >
      {markdown && (
        <div className="artifact-markdown" data-testid="chat-live-body">
          {body !== null &&
            (head && only ? (
              <div data-testid="chat-live-component">
                <Renderer response={only} library={injectedLibrary} />
              </div>
            ) : anyBlock ? (
              // CORE-467: a live artifact of components and text, rendered by the catalogue.
              <div data-testid="chat-live-component">
                <MessageBody text={body} textClassName="artifact-markdown" />
              </div>
            ) : (
              <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
                {body}
              </Markdown>
            ))}
        </div>
      )}
    </ComponentFrame>
  );
}

/** The text of `path`, read again when the artifact is updated; `null` until read. */
function useArtifactText(runId: string, path: string | null, updatedAt: string | null): string | null {
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    if (!path) return;
    let cancelled = false;
    fetchArtifact(runId, path)
      .then((body) => {
        if (!cancelled) setText(body);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [runId, path, updatedAt]);
  return text;
}
