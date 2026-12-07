import { useMemo } from "react";
import Markdown, { type Components } from "react-markdown";
import { Renderer } from "@openuidev/react-lang";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../../shared/markdown/plugins";
import { blockAsText, splitInjectedBlocks } from "../../../model/injectedBlocks";
import { injectedLibrary, isRenderable } from "./catalog";
import { InjectedReplyContext, useInjectedReply } from "./replyContext";
import "./injected.css";

/**
 * An agent message in Mode Chat: its text as markdown, its `openui` blocks as
 * components of the catalogue. A block PDO cannot render (invalid, partial,
 * out of the catalogue) stays on screen as the text the agent wrote. A live
 * artifact of a component (CORE-467) is the same markdown, so the artifact
 * viewers render it through this too.
 */
export default function MessageBody({
  text,
  answered = false,
  components = MARKDOWN_COMPONENTS,
  textClassName = "artifact-markdown ri-cv__md",
}: {
  text: string;
  /** The message's form already has its Réponse in the thread (CORE-468). */
  answered?: boolean;
  /** The markdown renderers of the text around the blocks (an artifact viewer passes its own). */
  components?: Components;
  textClassName?: string;
}) {
  const segments = useMemo(() => splitInjectedBlocks(text), [text]);
  const { send } = useInjectedReply();
  const reply = useMemo(() => ({ send, answered }), [send, answered]);
  return (
    <InjectedReplyContext.Provider value={reply}>
      {segments.map((s, i) => {
        if (s.kind === "block" && isRenderable(s.source)) {
          return <Renderer key={i} response={s.source} library={injectedLibrary} />;
        }
        const md = s.kind === "block" ? blockAsText(s.source) : s.text;
        return (
          <div key={i} className={textClassName} data-testid={s.kind === "block" ? "injected-fallback" : undefined}>
            <Markdown remarkPlugins={REMARK_PLUGINS} components={components}>
              {md}
            </Markdown>
          </div>
        );
      })}
    </InjectedReplyContext.Provider>
  );
}
