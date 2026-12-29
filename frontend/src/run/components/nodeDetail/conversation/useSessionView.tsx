import { useCallback, useState, type ReactNode } from "react";
import { useNodePanelMode } from "../../../../hooks/useNodePanelMode";
import type { NodePanelMode } from "../../../../lib/appearance";
import type { NodeState } from "../../../../shared/generated/NodeState";
import type { LastResume } from "../../../../shared/generated/LastResume";
import type { SecretRequest } from "../../../../shared/generated/SecretRequest";
import type { SetAside } from "../../../../shared/generated/SetAside";
import { conversationRefusal, shownMode } from "../../../model/conversation";
import { proposedAnswers, replyAwaited, replyOffered } from "../../../model/reply";
import { awaitsSecret, openRequest } from "../../../model/secretRequest";
import { AGENT_MIN_ROWS } from "../../../../session/model/minRows";
import { knownUnreadable, rememberUnreadable } from "../../../store/unreadableTranscripts";
import ReplyBox from "./ReplyBox";
import SecretRequestCard, { SecretNotice } from "./SecretRequestCard";
import SessionViewSwitch from "./SessionViewSwitch";
import { SetAsideTerminalFooter } from "../SetAsideBanner";
import { lazyView } from "../../../../shared/lib/lazyView";

const ConversationView = lazyView(() => import("./ConversationView"));

/** How the terminal of a node set aside reads: its last screen, read only. */
export interface FrozenTerminal {
  /** After « snapshot · » on its bar. */
  as: string;
  /** Under the pane: what it is and how to type again. */
  footer: ReactNode;
}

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
 * its wait proposes (CORE-367). A secret its agent requested shows its card in the
 * thread, or under the Terminal.
 *
 * A node of a Run set aside (ADR-0133) opens on the Conversation, the one view
 * that reads without a live session, and a pick of the tabs holds for this
 * panel alone: the Actor's choice stays for the other nodes. Its Réponse shows
 * under both modes, its terminal is its last screen.
 */
export function useSessionView({
  runId,
  node,
  isScript,
  iter,
  live,
  setAside = null,
  lastResume = null,
  secretRequests,
}: {
  runId: string;
  node: NodeState;
  isScript: boolean;
  /** The iteration on screen, and whether it still runs. */
  iter: number;
  live: boolean;
  /** ADR-0133: the Run set aside, and its last Reprise. */
  setAside?: SetAside | null;
  lastResume?: LastResume | null;
  /** The secrets the Run's nodes requested. */
  secretRequests?: readonly SecretRequest[];
}): {
  mode: NodePanelMode;
  zone: { sessionTabs: ReactNode; conversation: ReactNode; reply: ReactNode; frozen: FrozenTerminal | null; minRows?: number };
} {
  const { mode: preferred, setMode: setSaved } = useNodePanelMode();
  const aside = node.set_aside === true && setAside != null && iter === node.iter;
  // The card's switch, and the moment it was made for.
  const moment = `${node.node_id}/${iter}/${node.status}${aside ? "/aside" : ""}`;
  const [local, setLocal] = useState<{ mode: NodePanelMode; moment: string } | null>(null);
  // Dropped as soon as the node moves on, so a later wait never brings it back.
  if (local !== null && local.moment !== moment) setLocal(null);
  const [unreadable, setUnreadable] = useState<string | null | undefined>(() => knownUnreadable(node.harness));
  const refusal = conversationRefusal(isScript, unreadable);
  const mode = shownMode(aside ? "conversation" : preferred, local?.moment === moment ? local.mode : null, refusal);
  const pick = useCallback(
    (next: NodePanelMode) => {
      if (aside) {
        setLocal({ mode: next, moment });
        return;
      }
      setLocal(null);
      setSaved(next);
    },
    [aside, moment, setSaved],
  );
  const openTerminal = useCallback(() => setLocal({ mode: "terminal", moment }), [moment]);
  const markUnreadable = useCallback((harness: string | null) => {
    rememberUnreadable(harness);
    setUnreadable(harness);
  }, []);
  // The Terminal shows no thread: the card of the secret goes under it.
  const request = mode === "terminal" && iter === node.iter ? openRequest(node, secretRequests) : null;
  const reply =
    (mode === "conversation" || aside) && replyOffered({ node, iter, live, isScript }) ? (
      <ReplyBox
        key={`${runId}/${node.node_id}/${iter}`}
        runId={runId}
        nodeId={node.node_id}
        iter={iter}
        awaiting={replyAwaited(node)}
        awaitsAbove={awaitsSecret(node)}
        notice={awaitsSecret(node) && <SecretNotice />}
        proposed={proposedAnswers(node)}
        onOpenTerminal={openTerminal}
      />
    ) : null;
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
            setAside={setAside}
            lastResume={lastResume}
            secretRequests={secretRequests}
          />
        ) : null,
      // Under the Terminal too while set aside: nothing can be typed there.
      reply: request ? (
        // Scrolls as a whole in a short panel: the terminal above keeps a floor.
        <div className="ri-session__under" data-testid="under-terminal">
          <div className="ri-reply">
            <SecretRequestCard runId={runId} node={node} request={request} />
          </div>
          {reply}
        </div>
      ) : (
        reply
      ),
      frozen: aside
        ? {
            as: "set aside",
            footer: (
              <SetAsideTerminalFooter runId={runId} resume={setAside?.phase === "set_aside"} />
            ),
          }
        : null,
      // What is under the terminal (the secret's card) never squeezes the agent's window.
      minRows: isScript ? undefined : AGENT_MIN_ROWS,
    },
  };
}
