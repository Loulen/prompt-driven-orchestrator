import { useMemo } from "react";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { stripFrontmatter } from "../../model/frontmatter";
import { liveFileLabel, producedFiles, writtenAt } from "../../model/chatWork";
import { writeOrdinal } from "../../model/liveAnchor";
import { useArtifactText } from "../../store/useArtifactText";
import ComponentFrame from "./ComponentFrame";
import { injectedLibrary } from "./injected/catalog";
import type { LiveExpand } from "./liveExpand";
import { classifyLive } from "./injected/liveClass";
import MessageBody from "./injected/MessageBody";
import { InjectedReplyContext, useInjectedReply } from "./injected/replyContext";
import { Renderer } from "@openuidev/react-lang";

/**
 * A live artifact carrying a component, in the thread (CORE-462, single frame
 * CORE-482, only components CORE-490): one frame whose header holds the kind,
 * the caption, the file, a « live » mark and the time of the write, then
 * Expand, which opens the enlarged panel. A component alone in its file shows
 * whole, its tools in the header and no frame of its own; markdown mixing text
 * and components shows whole. Any other live artifact draws nothing here: the
 * Files list it (`ChatFiles`). A form stays sent once the thread holds its
 * Réponse, and is posed afresh when the agent writes the artifact again; from
 * its second write, the time says so (« 12:47 · 2nd write », CORE-483).
 */
export default function LiveComponent({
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
  const cls = useMemo(() => classifyLive(artifact.port_type, text), [artifact.port_type, text]);
  const { send } = useInjectedReply();
  const reply = useMemo(() => ({ send, answer }), [send, answer]);
  if (!file || text === null || !cls?.component) return null;
  const head = cls.head;
  const title = head?.title ?? artifact.name;
  const fileLabel = liveFileLabel(file.path);
  const time = [writtenAt(artifact.updated_at), writeOrdinal(writes)].filter(Boolean).join(" · ") || null;
  return (
    <ComponentFrame
      kind={head?.kind}
      title={title}
      file={fileLabel}
      live
      time={time}
      onExpand={() => onExpand({ artifact, title, head, answer, file: fileLabel, time })}
      testId="chat-live-artifact"
      dataLive={artifact.name}
    >
      {/* Keyed by its write: a rewrite poses a form afresh, even one sent from here. */}
      <div key={artifact.updated_at ?? ""} className="artifact-markdown" data-testid="chat-live-body">
        {head && cls.only ? (
          <div data-testid="chat-live-component">
            <InjectedReplyContext.Provider value={reply}>
              <Renderer response={cls.only} library={injectedLibrary} />
            </InjectedReplyContext.Provider>
          </div>
        ) : (
          // CORE-467: a live artifact of components and text, rendered by the catalogue.
          <div className="chat-art__mixed" data-testid="chat-live-component">
            <MessageBody text={stripFrontmatter(text)} answer={answer} textClassName="artifact-markdown" />
          </div>
        )}
      </div>
    </ComponentFrame>
  );
}
