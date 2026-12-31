import { Fragment, useEffect, useLayoutEffect, useMemo, useState, type ReactNode } from "react";
import { LoaderCircle, MessageSquare, TriangleAlert } from "lucide-react";
import { EmptyState, StatusIcon } from "../../../shared/ui/kit";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { SecretRequest } from "../../../shared/generated/SecretRequest";
import type { TranscriptEntry } from "../../../shared/generated/TranscriptEntry";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { NodeTypeIcon } from "../../../pipeline/components/NodeTypeIcon";
import { nodeStatusTone } from "../../../shared/ui/kit/statusMeta";
import { formAnswer, liveFormAnswer, needsTerminal, threadItems } from "../../model/conversation";
import { currentAction, producedFiles, workingSince } from "../../model/chatWork";
import { withSecretRows } from "../../model/secretRequest";
import { placeLiveArtifacts } from "../../model/liveAnchor";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { useSectionLive } from "../../store/useSectionLive";
import { formatClock } from "../../model/nodeDetailFormat";
import { formatDuration, useRunDuration } from "../../model/runDuration";
import { skippedUnrun } from "../../model/lastRan";
import type { ThreadSection } from "../../model/threadSections";
import { olderRemaining } from "../../model/transcript";
import { useTranscript } from "../../store/useTranscript";
import { STATUS_LABELS } from "../nodeDetail/labels";
import { OpenTerminalCard, ThreadRow, type ThreadTail } from "../nodeDetail/conversation/ConversationView";
import { InjectedReplyContext, type InjectedReply } from "./injected/replyContext";
import LiveComponent from "./LiveComponent";
import { useLiveExpand } from "./liveExpand";

const NO_REPLY: InjectedReply = { answer: null };
const NO_EXPAND = () => {};

/** What the page adds to one section: the current node's live artifacts, its « is working… » line, its forms' Réponse. */
export interface SectionExtras {
  /** The section's live artifacts as the page already reads them; absent: the section reads its own. */
  live?: readonly LiveArtifactIO[];
  /** What closes the section, under its last row. */
  renderTail?: (tail: ThreadTail) => ReactNode;
  /** How a form of the section answers; none: it does not. */
  reply?: InjectedReply;
  /**
   * The Transcript's last entry once read (`undefined` while the section has not reached it),
   * for the line above the Réponse box to tell what the agent waits for (CORE-488). The section
   * then shows no « Open the terminal » card of its own.
   */
  onLast?: (last: TranscriptEntry | undefined) => void;
}

/**
 * The band that opens a section and sticks at the top of the thread while
 * the section is read (CORE-489): the node's icon, its name, its status, the
 * iteration, its start → end and its duration.
 */
export function SectionSeparator({ section, runStatus }: { section: ThreadSection; runStatus: RunStatus }) {
  const duration = formatDuration(useRunDuration(section.startedAt, section.completedAt, runStatus));
  const start = formatClock(section.startedAt);
  const end = formatClock(section.completedAt);
  const tone = nodeStatusTone(section.status);
  return (
    <header className="chat-node__sep" data-st={tone} data-testid="chat-node-separator">
      <NodeTypeIcon type={section.nodeType} interactive={section.interactive} size={13} className="chat-node__icon" />
      <span className="chat-node__name" title={section.name}>
        {section.name}
      </span>
      <StatusIcon kind="node" status={section.status} title={STATUS_LABELS[section.status]} />
      <span className="chat-node__meta" data-testid="chat-node-meta">
        <span>iteration {section.iter}</span>
        {start && (
          <span className="chat-node__clock" title={`${start} → ${end ?? ""}`}>
            {start} → {end ?? ""}
          </span>
        )}
        {duration && <span>{duration}</span>}
      </span>
    </header>
  );
}

/**
 * One section of the thread (CONTEXT.md « Fil », CORE-489): one iteration of
 * one node, opened by its sticky separator. Until it nears the screen it is a
 * skeleton; loaded, it reads its Transcript from the newest end and loads its
 * older pages while its top is near. The brief PDO gave the node shows only
 * when the Apparence asks for it.
 */
export default function NodeSection({
  runId,
  runStatus,
  section,
  node,
  secretRequests,
  loaded,
  near,
  showBrief,
  onOpenTerminal,
  onSettle,
  extras,
}: {
  runId: string;
  runStatus: RunStatus;
  section: ThreadSection;
  /** The node's state, for its question cards and what it waits on. */
  node: NodeState | undefined;
  /** The secrets the Run's nodes requested. */
  secretRequests?: readonly SecretRequest[];
  /** Its Transcript is read (it neared the screen once, or it is live, or last). */
  loaded: boolean;
  /** Its top is near the screen: its older pages load. */
  near: boolean;
  showBrief: boolean;
  onOpenTerminal: () => void;
  /** The section's rows changed: the thread keeps the reader where they were. */
  onSettle: () => void;
  extras?: SectionExtras;
}) {
  return (
    <section
      className="chat-node"
      data-section={section.key}
      data-node={section.nodeId}
      data-live={section.live || undefined}
      data-testid="chat-node-section"
    >
      <SectionSeparator section={section} runStatus={runStatus} />
      {skippedUnrun(section) ? (
        // It never ran: no Transcript to read, no live artifact.
        <div className="chat-node__body" data-testid="chat-node-body">
          <SkippedNote text={section.skipped} />
        </div>
      ) : loaded ? (
        <SectionBody
          runId={runId}
          section={section}
          node={node}
          secretRequests={secretRequests}
          near={near}
          showBrief={showBrief}
          onOpenTerminal={onOpenTerminal}
          onSettle={onSettle}
          extras={extras}
        />
      ) : (
        <SectionSkeleton name={section.name} />
      )}
    </section>
  );
}

/** « Skipped. » and why, in the place of the messages. */
function SkippedNote({ text = "Skipped." }: { text?: string }) {
  return (
    <div data-testid="chat-node-skipped">
      <EmptyState icon={MessageSquare} layout="row">
        {text}
      </EmptyState>
    </div>
  );
}

/**
 * A section whose rows are not here yet: about a screen of skeleton, so the
 * sections above stay far from the screen until the reader goes up to them.
 */
function SectionSkeleton({ name }: { name: string }) {
  return (
    <div className="chat-node__loading" aria-label={`${name}, loaded as you scroll`} data-testid="chat-node-loading">
      <span />
      <span />
      <span />
    </div>
  );
}

function SectionBody({
  runId,
  section,
  node,
  secretRequests,
  near,
  showBrief,
  onOpenTerminal,
  onSettle,
  extras,
}: {
  runId: string;
  section: ThreadSection;
  node: NodeState | undefined;
  secretRequests?: readonly SecretRequest[];
  near: boolean;
  showBrief: boolean;
  onOpenTerminal: () => void;
  onSettle: () => void;
  extras?: SectionExtras;
}) {
  const { nodeId, iter, live } = section;
  const { view, loaded, error, loadOlder } = useTranscript(runId, nodeId, iter, live, "newest-first");
  const older = olderRemaining(view);
  const all = useMemo(() => threadItems(view.entries, older === 0), [view.entries, older]);
  const items = useMemo(() => {
    const said = showBrief ? all : all.filter((i) => i.kind !== "brief");
    return withSecretRows(said, { node, nodeId, iter, requests: secretRequests, fromStart: older === 0 });
  }, [all, showBrief, node, nodeId, iter, secretRequests, older]);
  const position = useMemo(() => new Map(items.map((item, at) => [item.key, at])), [items]);
  // CORE-490: the live artifacts carrying a component, each under the row of actions that last wrote it.
  const handed = extras?.live;
  const read = useSectionLive(runId, nodeId, iter, live, handed === undefined);
  const liveItems = handed ?? read;
  const produced = useMemo(() => liveItems.filter((a) => producedFiles(a).length > 0), [liveItems]);
  const onExpand = useLiveExpand();
  const anchors = useMemo(() => {
    const { anchored, tail } = placeLiveArtifacts(items, produced);
    const frame = (artifact: LiveArtifactIO, writes: number) => (
      <LiveComponent
        key={`${artifact.declared ? "d" : "f"}:${artifact.name}`}
        runId={runId}
        artifact={artifact}
        writes={writes}
        answer={liveFormAnswer(items, artifact.updated_at)}
        onExpand={onExpand ?? NO_EXPAND}
      />
    );
    const after = new Map<string, ReactNode>();
    for (const [key, at] of anchored) after.set(key, at.map((a) => frame(a.artifact, a.writes)));
    // A component no write of the rows read names (a `Bash` redirection, a page not loaded yet) closes
    // the section until its write is read; any other live artifact is only in the Files.
    return { after, foot: tail.map((artifact) => frame(artifact, 1)) };
  }, [items, produced, runId, onExpand]);
  const last = view.entries[view.entries.length - 1];
  const unreadable = loaded && !view.available;
  // The last entry must be the transcript's last to tell what the agent is blocked on.
  const transcriptLast = last && last.index === view.total - 1 ? last : undefined;
  const onLast = extras?.onLast;
  const showTerminalCard = live && !!node && !onLast && needsTerminal(node, iter, transcriptLast);
  useEffect(() => {
    onLast?.(transcriptLast);
  }, [onLast, transcriptLast]);

  // Its top near the screen: the older pages come, one after the other.
  useEffect(() => {
    if (near && older > 0) loadOlder();
  }, [near, older, view.entries.length, loadOlder]);

  // Rows landed (older ones above, newer ones below): the thread places the reader.
  useLayoutEffect(onSettle, [items, anchors, loaded, onSettle]);

  // Until its first rows land, the section keeps its skeleton's height: an empty body would bring
  // the section above near the screen, which would load and empty in turn, up to the top. A transcript
  // longer than a page first reads its counts, then its tail: waited for once, not past the next read.
  const [headView, setHeadView] = useState<typeof view | null>(null);
  if (loaded && headView === null) setHeadView(view);
  const tailRead = headView !== null && view !== headView;
  const waiting = !loaded || (view.available && view.total > 0 && view.entries.length === 0 && !tailRead);
  if (waiting && !error) return <SectionSkeleton name={section.name} />;

  return (
    <div className="chat-node__body" data-testid="chat-node-body">
      {error && (
        <div className="ri-tx__err" role="alert" data-testid="conversation-error" title={error}>
          <TriangleAlert size={14} strokeWidth={1.5} aria-hidden />
          <span className="min-w-0 truncate">{error}</span>
        </div>
      )}
      {loaded && !error && !unreadable && view.total === 0 && section.status !== "skipped" && (
        <div data-testid="conversation-empty">
          <EmptyState icon={live ? LoaderCircle : MessageSquare} layout="row" spin={live}>
            {live ? "Waiting for the first message" : "No message"}
          </EmptyState>
          {live && node?.status === "running" && (
            // No signal tells a TUI dialog (a trust prompt, a key to confirm) from an agent
            // still starting: the thread says where to look.
            <p className="ri-cv__hint">
              Nothing yet? The agent may be on a dialog only its terminal shows.{" "}
              <button type="button" className="ri-cv__hintlink" onClick={onOpenTerminal} data-testid="conversation-empty-terminal">
                Open the terminal
              </button>
            </p>
          )}
        </div>
      )}
      <InjectedReplyContext.Provider value={extras?.reply ?? NO_REPLY}>
        {items.map((item) => (
          // Always in its fragment: a row an anchor joins or leaves keeps its state (an unfolded row).
          <Fragment key={item.key}>
            <ThreadRow
              item={item}
              runId={runId}
              nodeId={nodeId}
              iter={iter}
              live={live}
              node={node}
              onOpenTerminal={onOpenTerminal}
              injected
              formAnswer={item.kind === "message" && item.from === "agent" ? formAnswer(items, position.get(item.key) ?? 0) : null}
            />
            {anchors.after.get(item.key)}
          </Fragment>
        ))}
      </InjectedReplyContext.Provider>
      {section.status === "skipped" && <SkippedNote text={section.skipped} />}
      {showTerminalCard && <OpenTerminalCard onOpen={onOpenTerminal} />}
      {anchors.foot}
      {extras?.renderTail?.({ action: currentAction(view.entries), since: workingSince(view.entries, null) })}
    </div>
  );
}
