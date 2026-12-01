import { useCallback, useState, type ReactNode } from "react";
import { useNodePanelMode } from "../../../../hooks/useNodePanelMode";
import type { NodePanelMode } from "../../../../lib/appearance";
import type { NodeState } from "../../../../shared/generated/NodeState";
import { conversationRefusal, shownMode } from "../../../model/conversation";
import { proposedAnswers, replyAwaited, replyOffered } from "../../../model/reply";
import { knownUnreadable, rememberUnreadable } from "../../../store/unreadableTranscripts";
import ConversationView from "./ConversationView";
import ReplyBox from "./ReplyBox";
import SessionViewSwitch from "./SessionViewSwitch";

/**
 * CORE-363: what a node's session zone shows — the Conversation or the
 * Terminal. The Actor's choice (their Apparence, written by the tabs), unless
 * this node has no Conversation (a script, a harness PDO does not read), or its
 * « Open the terminal » card switched this panel alone — for as long as the
 * node stays where it was (same node, iteration and status): once the wait
 * that asked for it ends, the panel is back on the Actor's choice. Gives the tabs, the
 * thread when the Conversation is on screen (`null`: the terminal), and the Réponse
 * box under it (CORE-365) while the node's current iteration lives (`null` otherwise,
 * and under the Terminal, where one types in the terminal itself), with the answers
 * its wait proposes (CORE-367).
 */
export function useSessionView({
  runId,
  node,
  isScript,
  iter,
  live,
}: {
  runId: string;
  node: NodeState;
  isScript: boolean;
  /** The iteration on screen, and whether it still runs. */
  iter: number;
  live: boolean;
}): { mode: NodePanelMode; zone: { sessionTabs: ReactNode; conversation: ReactNode; reply: ReactNode } } {
  const { mode: preferred, setMode: setPreferred } = useNodePanelMode();
  // The card's switch, and the moment it was made for.
  const moment = `${node.node_id}/${iter}/${node.status}`;
  const [local, setLocal] = useState<{ mode: NodePanelMode; moment: string } | null>(null);
  // Dropped as soon as the node moves on, so a later wait never brings it back.
  if (local !== null && local.moment !== moment) setLocal(null);
  const [unreadable, setUnreadable] = useState<string | null | undefined>(() => knownUnreadable(node.harness));
  const refusal = conversationRefusal(isScript, unreadable);
  const mode = shownMode(preferred, local?.moment === moment ? local.mode : null, refusal);
  const pick = useCallback(
    (next: NodePanelMode) => {
      setLocal(null);
      setPreferred(next);
    },
    [setPreferred],
  );
  const openTerminal = useCallback(() => setLocal({ mode: "terminal", moment }), [moment]);
  const markUnreadable = useCallback((harness: string | null) => {
    rememberUnreadable(harness);
    setUnreadable(harness);
  }, []);
  return {
    mode,
    zone: {
      sessionTabs: <SessionViewSwitch mode={mode} onChange={pick} refusal={refusal} />,
      conversation:
        mode === "conversation" ? (
          <ConversationView
            runId={runId}
            node={node}
            iter={iter}
            live={live}
            onUnreadable={markUnreadable}
            onOpenTerminal={openTerminal}
          />
        ) : null,
      reply: mode === "conversation" && replyOffered({ node, iter, live, isScript }) ? (
        <ReplyBox
          key={`${runId}/${node.node_id}/${iter}`}
          runId={runId}
          nodeId={node.node_id}
          iter={iter}
          awaiting={replyAwaited(node)}
          proposed={proposedAnswers(node)}
        />
      ) : null,
    },
  };
}
