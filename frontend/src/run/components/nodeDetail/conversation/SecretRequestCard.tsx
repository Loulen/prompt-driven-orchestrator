import { useState, type ClipboardEvent } from "react";
import { Check, CircleSlash, KeyRound, Lock } from "lucide-react";
import ActorLabel from "../../../../shared/actors/ActorLabel";
import type { NodeState } from "../../../../shared/generated/NodeState";
import type { SecretRequest } from "../../../../shared/generated/SecretRequest";
import { ApiError, apiErrorMessage } from "../../../../shared/http/client";
import { Button, TextInput, usePending } from "../../../../shared/ui/kit";
import { giveSecret, refuseSecret } from "../../../api/secrets";
import { formatClock } from "../../../model/nodeDetailFormat";
import { pastedLines, requestAwaits, SECRET_EMPTY_REASON } from "../../../model/secretRequest";
import { useWhyNotOnNode } from "../../../store/gestureRightsStore";

interface SecretRequestCardProps {
  runId: string;
  node?: Pick<NodeState, "node_id" | "status" | "iter"> | null;
  request: SecretRequest;
}

const SENT = "Sent: the agent is told";

/**
 * A secret the node's agent requested (CONTEXT.md « Secret confié »): a masked
 * field for whoever can answer the node, the request alone for the others, then
 * who gave or refused it. The value lives in the field until it is given,
 * never shown, and is in nothing the card says.
 */
export default function SecretRequestCard({ runId, node, request }: SecretRequestCardProps) {
  if (request.state === "open") {
    return requestAwaits(node, request) ? <OpenCard runId={runId} request={request} /> : null;
  }
  return (
    <div className="ri-cv__card ri-qc" data-state={request.state} data-testid="secret-card">
      <div className="ri-qc__answer ri-secret__settled">
        {request.state === "given" ? (
          <Check size={14} strokeWidth={1.75} className="text-st-done" aria-hidden />
        ) : (
          <CircleSlash size={14} strokeWidth={1.75} aria-hidden />
        )}
        <span>
          <SettledLine request={request} />
        </span>
      </div>
    </div>
  );
}

function SettledLine({ request }: { request: SecretRequest }) {
  const name = <code className="ri-secret__name">{request.name}</code>;
  const by = request.settled_by && (
    <>
      {" by "}
      <ActorLabel actor={request.settled_by} />
    </>
  );
  if (request.state === "given") {
    const at = formatClock(request.settled_at ?? null);
    return (
      <>
        {name} given{by}
        {at && ` · ${at}`} · for this Run only
      </>
    );
  }
  return (
    <>
      {name} {request.state === "refused" ? <>refused{by}</> : "not given"} · the agent continues without it
    </>
  );
}

function OpenCard({ runId, request }: { runId: string; request: SecretRequest }) {
  const { name, node_id: nodeId } = request;
  const refusal = useWhyNotOnNode(runId, nodeId)("send_text");
  return (
    <div className="ri-cv__card ri-qc" data-state="open" data-testid="secret-card">
      <div className="d-caps ri-cv__cardlabel ri-qc__label">Secret requested</div>
      <div className="ri-qc__line ri-secret__ask">
        <KeyRound size={14} strokeWidth={1.5} aria-hidden />
        <span>
          The agent asks for <code className="ri-secret__name">{name}</code>
        </span>
      </div>
      <span className="ri-qc__hint">
        Only this Run's nodes can use it, through <code>pdo secret exec</code>. Erased when the Run ends. Never shown in
        the Conversation or the transcript.
      </span>
      {refusal === undefined ? (
        <SecretField runId={runId} nodeId={nodeId} name={name} />
      ) : (
        <span className="ri-qc__hint ri-secret__reader" title={refusal} data-testid="secret-reader">
          Someone who can answer this node gives it. You see the request only.
        </span>
      )}
    </div>
  );
}

/** Under the Terminal, in a short window, the card scrolls: what appears below its fold is brought up. */
const bringIntoView = (element: HTMLElement | null) =>
  element?.scrollIntoView?.({ block: "nearest", inline: "nearest" });

function SecretField({ runId, nodeId, name }: { runId: string; nodeId: string; name: string }) {
  const [value, setValue] = useState("");
  // A value of several lines, which the one-line field cannot hold.
  const [lines, setLines] = useState<number | null>(null);
  const [sent, setSent] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { pending, run } = usePending();
  const empty = value.trim() === "";
  const locked = sent || !!pending;

  const keep = (next: string, nextLines: number | null) => {
    setValue(next);
    setLines(nextLines);
    setError(null);
  };

  const settle = (gesture: () => Promise<unknown>) =>
    run(async () => {
      setError(null);
      try {
        await gesture();
        keep("", null);
        setSent(true);
      } catch (e) {
        setError(e instanceof ApiError ? apiErrorMessage(e.body, e.message) : e instanceof Error ? e.message : String(e));
      }
    });
  const give = () => {
    if (!empty && !locked) void settle(() => giveSecret(runId, name, value));
  };

  const onPaste = (e: ClipboardEvent<HTMLInputElement>) => {
    const pasted = pastedLines(e.clipboardData.getData("text"));
    if (!pasted) return;
    e.preventDefault();
    keep(pasted.value, pasted.lines);
  };

  return (
    <>
      <TextInput
        type="password"
        mono
        className="ri-secret__field"
        placeholder={lines ? `${lines} lines pasted` : "Paste the value"}
        aria-label={`Value of ${name}`}
        autoComplete="off"
        spellCheck={false}
        disabled={locked}
        // Several lines are said by the placeholder: typing over them starts again.
        value={lines ? "" : value}
        onChange={(e) => keep(e.target.value, null)}
        onPaste={onPaste}
        onKeyDown={(e) => {
          if (e.key === "Enter") give();
        }}
        data-testid="secret-value"
      />
      <div className="ri-qc__foot">
        <Button
          tone="primary"
          icon={Lock}
          disabledReason={sent ? SENT : empty ? SECRET_EMPTY_REASON : undefined}
          pending={pending && "Sending…"}
          onClick={give}
          data-testid="secret-give"
        >
          Give it to the Run
        </Button>
        <Button
          tone="ghost"
          disabledReason={sent ? SENT : pending ? "Sending…" : undefined}
          onClick={() => void settle(() => refuseSecret(runId, nodeId, name))}
          data-testid="secret-refuse"
        >
          Refuse
        </Button>
      </div>
      {error && (
        <span ref={bringIntoView} className="ri-qc__error" role="alert" data-testid="secret-error">
          {error}
        </span>
      )}
    </>
  );
}

/** Above the Réponse box while the node waits for a secret. */
export function SecretNotice() {
  return (
    <p className="ri-secret__notice" data-testid="secret-notice">
      <Lock size={12} strokeWidth={1.5} aria-hidden />
      Don't paste the value here: messages are kept in the transcript. Use the card above.
    </p>
  );
}
