import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import Markdown from "react-markdown";
import { LoaderCircle, MessageSquare, SquareTerminal, TriangleAlert } from "lucide-react";
import { Button, EmptyState } from "../../../../shared/ui/kit";
import type { NodeState } from "../../../../shared/generated/NodeState";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../../shared/markdown/plugins";
import { useFollowBottom } from "../../../../hooks/useFollowBottom";
import { brandName } from "../../../../shared/ui/brand/brand";
import { needsTerminal, threadItems, type ThreadItem } from "../../../model/conversation";
import { olderRemaining } from "../../../model/transcript";
import type { CurrentAction } from "../../../model/chatWork";
import { withSecretRows } from "../../../model/secretRequest";
import { withSetAsideRows } from "../../../model/setAsideThread";
import type { LastResume } from "../../../../shared/generated/LastResume";
import type { SecretRequest } from "../../../../shared/generated/SecretRequest";
import type { SetAside } from "../../../../shared/generated/SetAside";
import { useTranscript } from "../../../store/useTranscript";
import ActivityRow from "./ActivityRow";
import BriefRow from "./BriefRow";
import QuestionCard from "./QuestionCard";
import SecretRequestCard from "./SecretRequestCard";
import MessageBody from "../../chat/injected/MessageBody";

/** How close to the top of the thread the older entries start loading, in px. */
const LOAD_AHEAD = 160;

interface ConversationViewProps {
  runId: string;
  node: Pick<NodeState, "node_id" | "status" | "iter" | "awaiting" | "set_aside">;
  /** The iteration on screen. */
  iter: number;
  /** The iteration still runs: the thread follows it. */
  live: boolean;
  /** The Transcript said PDO does not read this node: the harness it named (`null`: no agent). */
  onUnreadable: (harness: string | null) => void;
  /** « Open the terminal »: this panel only, the Actor's choice stays. */
  onOpenTerminal: () => void;
  /** ADR-0133: the Run set aside, and its last Reprise: PDO's lines about them. */
  setAside?: SetAside | null;
  lastResume?: LastResume | null;
  /** The secrets the Run's nodes requested. */
  secretRequests?: readonly SecretRequest[];
}

/** What the thread tells its tail: the transcript read so far. */
export interface ThreadTail {
  /** The tool call in progress, if any. */
  action: CurrentAction | null;
  /** When the agent's turn began (a person's latest message), else `null`. */
  since: string | null;
}

/**
 * The Mode Conversation's thread (CONTEXT.md « Mode Conversation », CORE-363):
 * the iteration's Transcript read as a chat, oldest at the top, anchored at the
 * bottom — the brief folded, the agent's messages on the left, a person's on
 * the right, PDO's lines centred, tool calls folded into activity rows. It
 * follows the agent live without moving a reader who scrolled up; older
 * entries load as the reader nears the top. The Transcript tab keeps its own
 * order and its detail.
 */
export default function ConversationView(props: ConversationViewProps) {
  return <Thread key={`${props.runId}/${props.node.node_id}/${props.iter}`} {...props} />;
}

function Thread({ runId, node, iter, live, onUnreadable, onOpenTerminal, setAside, lastResume, secretRequests }: ConversationViewProps) {
  const nodeId = node.node_id;
  // Read from the newest end: the thread opens on its latest lines.
  const { view, loaded, error, loadOlder } = useTranscript(runId, nodeId, iter, live, "newest-first");
  const scrollRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const lastHeight = useRef(0);
  // A component that grows between two renders: an older page landing above measures from there.
  const onResize = useCallback(() => {
    if (scrollRef.current) lastHeight.current = scrollRef.current.scrollHeight;
  }, []);
  const { followingRef, handleScroll, scrollTo } = useFollowBottom(scrollRef, listRef, onResize);
  const older = olderRemaining(view);
  const nodeSetAside = node.set_aside === true;
  const items = useMemo(
    () =>
      withSetAsideRows(threadItems(view.entries, older === 0), {
        nodeId,
        iter,
        nodeIter: node.iter,
        nodeSetAside,
        setAside,
        lastResume,
      }),
    [view.entries, older, nodeId, iter, node.iter, nodeSetAside, setAside, lastResume],
  );
  const { status, iter: nodeIter } = node;
  const rows = useMemo(
    () =>
      withSecretRows(items, {
        node: { node_id: nodeId, status, iter: nodeIter },
        nodeId,
        iter,
        requests: secretRequests,
        fromStart: older === 0,
      }),
    [items, nodeId, status, nodeIter, iter, secretRequests, older],
  );
  const last = view.entries[view.entries.length - 1];
  // The last entry must be the transcript's last to tell what the agent is blocked on.
  const showTerminalCard = needsTerminal(node, iter, last && last.index === view.total - 1 ? last : undefined);

  const unreadable = loaded && !view.available;
  useEffect(() => {
    if (unreadable) onUnreadable(view.harness);
  }, [unreadable, view.harness, onUnreadable]);

  // Older entries landed above: keep what the reader sees where it is. Else, a
  // reader at the bottom follows what arrives.
  const first = view.entries[0]?.index;
  const lastFirst = useRef<number | undefined>(undefined);
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const prepended = lastFirst.current !== undefined && first !== undefined && first < lastFirst.current;
    if (prepended) scrollTo(el.scrollTop + el.scrollHeight - lastHeight.current);
    else if (followingRef.current) scrollTo(el.scrollHeight);
    lastFirst.current = first;
    lastHeight.current = el.scrollHeight;
  });

  // A thread shorter than the pane leaves nothing to scroll: load on.
  useEffect(() => {
    const el = scrollRef.current;
    if (el && view.entries.length > 0 && older > 0 && el.scrollHeight <= el.clientHeight + LOAD_AHEAD) loadOlder();
  }, [view.entries.length, older, loadOlder]);

  const onScroll = () => {
    handleScroll();
    const el = scrollRef.current;
    if (el && older > 0 && el.scrollTop < LOAD_AHEAD) loadOlder();
  };

  return (
    <div className="ri-cv" data-testid="conversation-view">
      <div ref={scrollRef} onScroll={onScroll} className="ri-cv__scroll" data-testid="conversation-scroll">
        <div ref={listRef} className="ri-cv__list">
          {older > 0 && (
            <button type="button" className="ri-cv__older" data-testid="conversation-older" onClick={loadOlder}>
              +{older} earlier {older === 1 ? "entry" : "entries"} · loaded as you scroll
            </button>
          )}
          {error && (
            <div className="ri-tx__err" role="alert" data-testid="conversation-error" title={error}>
              <TriangleAlert size={14} strokeWidth={1.5} aria-hidden />
              <span className="min-w-0 truncate">{error}</span>
            </div>
          )}
          {node.status === "pending" ? (
            <div data-testid="conversation-empty">
              <EmptyState icon={MessageSquare} layout="row">
                The node has not started
              </EmptyState>
            </div>
          ) : (
            loaded &&
            !error &&
            !unreadable &&
            view.total === 0 && (
              <div data-testid="conversation-empty">
                <EmptyState icon={live ? LoaderCircle : MessageSquare} layout="row" spin={live}>
                  {live ? "Waiting for the first message" : "No message"}
                </EmptyState>
                {live && node.status === "running" && (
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
            )
          )}
          {rows.map((item) => (
            <ThreadRow key={item.key} item={item} runId={runId} nodeId={nodeId} iter={iter} live={live} node={node} onOpenTerminal={onOpenTerminal} />
          ))}
          {showTerminalCard && <OpenTerminalCard onOpen={onOpenTerminal} />}
        </div>
      </div>
    </div>
  );
}

export function ThreadRow({
  item,
  runId,
  nodeId,
  iter,
  live,
  node,
  onOpenTerminal,
  injected,
  formAnswer = null,
}: {
  item: ThreadItem;
  runId: string;
  nodeId: string;
  iter: number;
  live: boolean;
  /** The node, for a question card to tell whether it can answer (absent: a preview). */
  node?: ConversationViewProps["node"];
  onOpenTerminal?: () => void;
  injected?: boolean;
  /** The Réponse the agent message's form already has (CORE-468), or `null`. */
  formAnswer?: string | null;
}) {
  switch (item.kind) {
    case "question":
      return (
        <QuestionCard
          runId={runId}
          nodeId={nodeId}
          iter={iter}
          live={live}
          node={node}
          tool={item.tool}
          onOpenTerminal={onOpenTerminal}
        />
      );
    case "secret":
      return <SecretRequestCard runId={runId} node={node} request={item.request} />;
    case "brief":
      return <BriefRow text={item.text} />;
    case "activity":
      return <ActivityRow runId={runId} nodeId={nodeId} iter={iter} tools={item.tools} live={live} digest={injected} />;
    case "runtime":
      return (
        <div className="ri-cv__pdo" data-testid="conversation-runtime" title={item.text}>
          {brandName()}: {item.text}
        </div>
      );
    case "notice":
      return (
        <div className="ri-cv__pdo" data-kind="notice" data-testid="conversation-notice" title={item.text}>
          {item.text}
        </div>
      );
    case "message":
      // Mode Chat: the message's text in bubbles, each component in its own frame beside them (CORE-482).
      if (injected && item.from === "agent") return <MessageBody text={item.text} answer={formAnswer} bubbles />;
      return (
        <article
          className="ri-cv__msg"
          data-from={item.from}
          data-entry={item.index}
          data-testid={`conversation-message-${item.from}`}
        >
          <div className="artifact-markdown ri-cv__md">
            <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
              {item.text}
            </Markdown>
          </div>
        </article>
      );
  }
}

/**
 * The node waits on something only its terminal shows (a dialog of the TUI, a
 * wait with no question): one click switches this panel to its terminal.
 */
export function OpenTerminalCard({ onOpen }: { onOpen: () => void }) {
  return (
    <div className="ri-cv__card" data-testid="conversation-open-terminal">
      <div className="d-caps ri-cv__cardlabel">Your input needed</div>
      <p className="ri-cv__cardtext">The agent waits on something only its terminal shows: answer it there.</p>
      <Button size="sm" icon={SquareTerminal} onClick={onOpen} data-testid="conversation-open-terminal-btn">
        Open the terminal
      </Button>
    </div>
  );
}
