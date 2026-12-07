import { useMemo, useState, type ReactNode } from "react";
import { KindIcon } from "./ComponentFrame";
import type { InjectedKind } from "./injected/catalog";
import { ComponentFrameContext } from "./injected/frame";
import { InjectedReplyContext, type InjectedReply } from "./injected/replyContext";

/**
 * A component enlarged from its frame in the thread (CORE-482), written in a
 * message or a live artifact alike: the panel's header is the frame's (the
 * kind, the caption once, the component's tools), and the component inside
 * draws no caption nor border. The enlarged copy reads; the form in the
 * thread is the one that answers, and an answered one shows here locked with
 * its values. `children` receives the header to give the panel.
 */
export default function ExpandedFrame({
  kind,
  title,
  answer = null,
  file,
  time,
  children,
}: {
  kind?: InjectedKind;
  title: string;
  /** The Réponse the form already has in the thread, or `null`. */
  answer?: string | null;
  /** The live file it is written in, and the time of the write. */
  file?: string;
  time?: string | null;
  children: (header: ReactNode) => ReactNode;
}) {
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const slot = useMemo(() => ({ tools }), [tools]);
  const readOnly = useMemo<InjectedReply>(() => ({ answer }), [answer]);
  const header = (
    <span className="art__title chat-art__expanded" data-testid="chat-expanded-head">
      <KindIcon kind={kind} />
      <span className="art__port" title={title}>
        {title}
      </span>
      {(file || time) && (
        <span className="chat-art__where">
          {file && <code className="chat-art__file">{file}</code>}
          {time && <span className="chat-art__time">{time}</span>}
        </span>
      )}
      <span ref={setTools} className="chat-art__tools" data-testid="chat-expanded-tools" />
    </span>
  );
  return (
    <InjectedReplyContext.Provider value={readOnly}>
      <ComponentFrameContext.Provider value={slot}>{children(header)}</ComponentFrameContext.Provider>
    </InjectedReplyContext.Provider>
  );
}
