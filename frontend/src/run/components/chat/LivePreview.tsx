import { useEffect, useMemo, useState } from "react";
import Markdown from "react-markdown";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../shared/markdown/plugins";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { fetchArtifact } from "../../api/artifacts";
import { stripFrontmatter } from "../../model/frontmatter";
import { liveFileLabel, producedFiles, writtenAt } from "../../model/chatWork";
import { splitInjectedBlocks } from "../../model/injectedBlocks";
import { writeOrdinal } from "../../model/liveAnchor";
import ComponentFrame from "./ComponentFrame";
import { blockHead, injectedLibrary, isRenderable, type BlockHead } from "./injected/catalog";
import MessageBody from "./injected/MessageBody";
import { InjectedReplyContext, useInjectedReply } from "./injected/replyContext";
import { Renderer } from "@openuidev/react-lang";

/**
 * A live artifact in the thread (CORE-462, single frame CORE-482): one frame
 * whose header holds the kind, the caption, the file, a « live » mark and the
 * time of the write, then Expand, which opens the enlarged panel. An artifact
 * that is one component of the catalogue shows it whole, its tools in the
 * header and no frame of its own; markdown mixing text and components shows
 * whole; text alone shows cut; any other type shows its header, Expand
 * reaching the rest. A form stays sent once the thread holds its Réponse, and
 * is posed afresh when the agent writes the artifact again; from its second
 * write, the time says so (« 12:47 · 2nd write », CORE-483). Expand hands the
 * component's kind and caption on, for the panel to read like the frame.
 */
export default function LivePreview({
  runId,
  artifact,
  writes = 1,
  answer = null,
  onExpand,
}: {
  runId: string;
  artifact: LiveArtifactIO;
  /** The writes of its file the thread holds: from the second, the header counts them (CORE-483). */
  writes?: number;
  /** The Réponse its form already has in the thread, or `null`: it stays sent after a reload. */
  answer?: string | null;
  onExpand: (expand: LiveExpand) => void;
}) {
  const file = producedFiles(artifact)[0];
  const markdown = artifact.port_type === "markdown" && !!file;
  const text = useArtifactText(runId, markdown ? file.path : null, artifact.updated_at);
  const body = text === null ? null : stripFrontmatter(text);
  const segments = useMemo(() => (body === null ? [] : splitInjectedBlocks(body)), [body]);
  // A component alone in its file: the frame is the component's.
  const only = segments.length === 1 && segments[0].kind === "block" ? segments[0].source : null;
  const head = useMemo(() => (only ? blockHead(only) : null), [only]);
  const anyBlock = segments.some((s) => s.kind === "block" && isRenderable(s.source));
  const { send } = useInjectedReply();
  const reply = useMemo(() => ({ send, answer }), [send, answer]);
  const title = head?.title ?? artifact.name;
  const fileLabel = file ? liveFileLabel(file.path) : undefined;
  const time = [writtenAt(artifact.updated_at), writeOrdinal(writes)].filter(Boolean).join(" · ") || null;
  return (
    <ComponentFrame
      kind={head?.kind}
      title={title}
      file={fileLabel}
      live
      time={time}
      onExpand={() => onExpand({ artifact, title, head, answer, file: fileLabel, time })}
      // Text alone is cut to a preview; components show whole (a table among text keeps its rows).
      cut={!anyBlock}
      testId="chat-live-preview"
      dataLive={artifact.name}
    >
      {markdown && (
        // Keyed by its write: a rewrite poses a form afresh, even one sent from here.
        <div key={artifact.updated_at ?? ""} className="artifact-markdown" data-testid="chat-live-body">
          {body !== null &&
            (head && only ? (
              <div data-testid="chat-live-component">
                <InjectedReplyContext.Provider value={reply}>
                  <Renderer response={only} library={injectedLibrary} />
                </InjectedReplyContext.Provider>
              </div>
            ) : anyBlock ? (
              // CORE-467: a live artifact of components and text, rendered by the catalogue.
              <div className="chat-art__mixed" data-testid="chat-live-component">
                <MessageBody text={body} answer={answer} textClassName="artifact-markdown" />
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

/** A live artifact enlarged from its frame, read like the frame (CORE-482). */
export interface LiveExpand {
  artifact: LiveArtifactIO;
  /** The frame's caption. */
  title: string;
  /** The component the artifact is, alone in its file; `null` otherwise. */
  head: BlockHead | null;
  /** The Réponse its form already has, or `null`. */
  answer: string | null;
  /** The file it is written in and the time of the write: a phone's frame leaves them to the panel (CORE-484). */
  file?: string;
  time?: string | null;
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
