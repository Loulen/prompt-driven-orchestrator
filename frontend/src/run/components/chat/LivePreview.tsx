import { useEffect, useState } from "react";
import Markdown from "react-markdown";
import { Maximize2 } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../shared/markdown/plugins";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { fetchArtifact } from "../../api/artifacts";
import { stripFrontmatter } from "../../model/frontmatter";
import { producedFiles } from "../../model/chatWork";
import { hasInjectedBlock } from "../../model/injectedBlocks";
import MessageBody from "./injected/MessageBody";

/**
 * A live artifact in the thread (design A2 « Inline preview », CORE-462): the
 * artifact itself, cut, under a header with its name, a « live » mark and
 * Expand, which opens the enlarged panel. Only a markdown artifact shows its
 * text; any other type shows its header, Expand reaching the rest.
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
  return (
    <section className="chat-art" data-testid="chat-live-preview" data-live={artifact.name} aria-label={artifact.name}>
      <header className="chat-art__head">
        <span className="chat-art__name">{artifact.name}</span>
        <span className="chat-art__live" data-testid="chat-live-mark">
          live
        </span>
        <span className="chat-art__sp" />
        <Button size="sm" icon={Maximize2} onClick={() => onExpand(artifact)} data-testid="chat-live-expand">
          Expand
        </Button>
      </header>
      {markdown && (
        <div className="chat-art__body artifact-markdown" data-testid="chat-live-body">
          {text !== null &&
            (hasInjectedBlock(text) ? (
              // CORE-467: a live artifact of a component, rendered by the catalogue.
              <div data-testid="chat-live-component">
                <MessageBody text={stripFrontmatter(text)} textClassName="artifact-markdown" />
              </div>
            ) : (
              <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
                {stripFrontmatter(text)}
              </Markdown>
            ))}
        </div>
      )}
    </section>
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
