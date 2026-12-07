import { useMemo, useState } from "react";
import Markdown, { type Components } from "react-markdown";
import { Renderer } from "@openuidev/react-lang";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../../shared/markdown/plugins";
import { blockAsText, splitInjectedBlocks, threadParts, type MessageSegment } from "../../../model/injectedBlocks";
import MarkdownArtifactModal from "../../MarkdownArtifactModal";
import ComponentFrame, { KindIcon } from "../ComponentFrame";
import { ComponentFrameContext } from "./frame";
import { blockHead, injectedLibrary, isRenderable } from "./catalog";
import { InjectedReplyContext, useInjectedReply } from "./replyContext";
import "./injected.css";

/**
 * An agent message in Mode Chat: its text as markdown, its `openui` blocks as
 * components of the catalogue. A block PDO cannot render (invalid, partial,
 * out of the catalogue) stays on screen as the text the agent wrote. A live
 * artifact of a component (CORE-467) is the same markdown, so the artifact
 * viewers render it through this too.
 *
 * In the thread (`bubbles`, CORE-482), each component leaves the message's
 * bubble for one frame of its own at the thread's width, at its place; the
 * text around it stays in bubbles, in the order the agent wrote it.
 */
export default function MessageBody({
  text,
  answered = false,
  components = MARKDOWN_COMPONENTS,
  textClassName = "artifact-markdown ri-cv__md",
  bubbles = false,
}: {
  text: string;
  /** The message's form already has its Réponse in the thread (CORE-468). */
  answered?: boolean;
  /** The markdown renderers of the text around the blocks (an artifact viewer passes its own). */
  components?: Components;
  textClassName?: string;
  /** Lay the message out in the thread: text in agent bubbles, each component in its frame. */
  bubbles?: boolean;
}) {
  const segments = useMemo(() => splitInjectedBlocks(text), [text]);
  const parts = useMemo(() => (bubbles ? threadParts(segments, isRenderable) : null), [bubbles, segments]);
  const { send } = useInjectedReply();
  const reply = useMemo(() => ({ send, answered }), [send, answered]);
  const textOf = (s: MessageSegment, i: number) => (
    <SegmentText key={i} segment={s} components={components} className={textClassName} />
  );
  return (
    <InjectedReplyContext.Provider value={reply}>
      {parts
        ? parts.map((p, i) =>
            p.kind === "component" ? (
              <BlockFrame key={i} source={p.source} />
            ) : (
              <article key={i} className="ri-cv__msg" data-from="agent" data-testid="conversation-message-agent">
                {p.segments.map(textOf)}
              </article>
            ),
          )
        : segments.map((s, i) =>
            s.kind === "block" && isRenderable(s.source) ? (
              <Renderer key={i} response={s.source} library={injectedLibrary} />
            ) : (
              textOf(s, i)
            ),
          )}
    </InjectedReplyContext.Provider>
  );
}

/** A text segment, or a block that stays the text the agent wrote. */
function SegmentText({ segment, components, className }: { segment: MessageSegment; components: Components; className: string }) {
  const md = segment.kind === "block" ? blockAsText(segment.source) : segment.text;
  return (
    <div className={className} data-testid={segment.kind === "block" ? "injected-fallback" : undefined}>
      <Markdown remarkPlugins={REMARK_PLUGINS} components={components}>
        {md}
      </Markdown>
    </div>
  );
}

const READ_ONLY = { answered: false };

/**
 * A component written in a message, in its frame; Expand reads it in the
 * enlarged panel, whose header is the frame's: the kind, the caption once, the
 * component's tools. The component inside draws no caption nor border.
 */
function BlockFrame({ source }: { source: string }) {
  const head = useMemo(() => blockHead(source), [source]);
  const [expanded, setExpanded] = useState(false);
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const slot = useMemo(() => ({ tools }), [tools]);
  const title = head?.title ?? head?.kind ?? "Component";
  return (
    <>
      <ComponentFrame kind={head?.kind} title={title} onExpand={() => setExpanded(true)} testId="chat-component">
        <Renderer response={source} library={injectedLibrary} />
      </ComponentFrame>
      {expanded && (
        // The enlarged copy reads; the form in the thread is the one that answers.
        <InjectedReplyContext.Provider value={READ_ONLY}>
          <ComponentFrameContext.Provider value={slot}>
            <MarkdownArtifactModal
              runId=""
              portName={title}
              portType="markdown"
              source={{ kind: "inline", content: blockAsText(source) }}
              onClose={() => setExpanded(false)}
              header={
                <span className="art__title" data-testid="chat-expanded-head">
                  <KindIcon kind={head?.kind} />
                  <span className="art__port" title={title}>
                    {title}
                  </span>
                  <span ref={setTools} className="chat-art__tools" data-testid="chat-expanded-tools" />
                </span>
              }
            />
          </ComponentFrameContext.Provider>
        </InjectedReplyContext.Provider>
      )}
    </>
  );
}
