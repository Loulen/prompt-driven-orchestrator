import { useEffect, useState } from "react";
import { FileText, Maximize2 } from "lucide-react";
import { IconButton } from "../../../shared/ui/kit";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { producedFiles, writtenAt } from "../../model/chatWork";
import { useArtifactText } from "../../store/useArtifactText";
import { KindIcon } from "./ComponentFrame";
import { classifyLive, liveTypeLabel } from "./injected/liveClass";
import { PORT_ICON } from "../nodeDetail/portIcon";
import { openFromAnywhere } from "../nodeDetail/openFromAnywhere";

/**
 * One live artifact in the Files of the Mode Chat (CORE-490, design « Live
 * artifacts », variant A): a live dot, the icon of its type, its name, its
 * type (`component · table` for one the thread shows), its path, the time of
 * its last write and Expand. Each write after the row is on screen pulses it
 * once and marks it fresh until opened. A declared one not written yet shows
 * dashed, « not produced ».
 */
export default function ChatLiveRow({
  runId,
  artifact,
  onOpen,
}: {
  runId: string;
  artifact: LiveArtifactIO;
  onOpen: () => void;
}) {
  const file = producedFiles(artifact)[0];
  const markdown = artifact.port_type === "markdown" && !!file;
  const text = useArtifactText(runId, markdown ? file.path : null, artifact.updated_at);
  const cls = classifyLive(artifact.port_type, text);
  const { pulse, fresh, seen } = useWritePulse(`${runId}\n${artifact.path}`, artifact.updated_at);

  if (!file) {
    return (
      <div
        className="ri-port ri-port--card chat-live-row"
        data-testid="chat-live-row"
        data-live={artifact.name}
        data-produced="false"
        data-pending
        title={`${artifact.name} · not produced`}
      >
        <div className="ri-port__line">
          <span className="ri-dot" aria-hidden />
          <span className="ri-port__name">{artifact.name}</span>
          <span className="ri-port__where">not produced</span>
        </div>
      </div>
    );
  }

  const open = () => {
    seen();
    onOpen();
  };
  const Icon = PORT_ICON[artifact.port_type] ?? FileText;
  const time = writtenAt(artifact.updated_at);
  const type = liveTypeLabel(artifact.port_type, cls);
  return (
    <div
      className="ri-port ri-port--card chat-live-row"
      data-testid="chat-live-row"
      data-live={artifact.name}
      data-produced="true"
      data-component={cls?.component || undefined}
      data-pulse={pulse ?? undefined}
      data-fresh={fresh || undefined}
      data-open
      title={`${artifact.name} · ${artifact.path}`}
      onClick={openFromAnywhere(open)}
    >
      <div className="ri-port__line">
        <span className="ri-dot" data-live aria-label="live" role="img" />
        {cls?.component ? (
          <KindIcon kind={cls.head?.kind} className="ri-port__ic" />
        ) : (
          <Icon size={14} strokeWidth={1.5} className="ri-port__ic" aria-hidden />
        )}
        <button type="button" className="ri-port__name" onClick={open} data-testid="chat-live-row-open">
          {artifact.name}
        </button>
        <span className="d-chip d-chip--mono" data-testid="chat-live-type" title={type}>
          <span className="chat-live-row__type">{type}</span>
        </span>
        <span className="ri-port__where ri-port__where--yield">{artifact.path}</span>
        {time && (
          <time className="chat-live-row__when" dateTime={artifact.updated_at ?? undefined} data-testid="chat-live-when">
            {time}
          </time>
        )}
        <span className="ri-port__tools">
          <IconButton icon={Maximize2} size="sm" label={`Expand ${artifact.name}`} onClick={open} data-testid="chat-live-expand-row" />
        </span>
      </div>
    </div>
  );
}

/** The pulse's length, as `chatMode.css` animates it. */
const PULSE_MS = 1400;

/**
 * The rows marked fresh and not opened yet, by run and path: the mark outlives
 * the row (the scope switched, the drawer closed) until the person opens the
 * artifact.
 */
const freshWrites = new Set<string>();

/**
 * A write seen while the row is on screen: the row pulses once (`pulse`
 * alternates so two writes in a row each restart the animation, `null` once
 * it is over) and stays fresh until opened. The write the row is first drawn
 * with does neither; a mark left by an earlier row stays.
 */
function useWritePulse(key: string, version: string | null) {
  const [last, setLast] = useState(version);
  const [count, setCount] = useState(0);
  const [pulsing, setPulsing] = useState(false);
  const [fresh, setFresh] = useState(() => freshWrites.has(key));
  if (version !== last) {
    setLast(version);
    setCount((c) => c + 1);
    setPulsing(true);
    setFresh(true);
  }
  useEffect(() => {
    if (fresh) freshWrites.add(key);
  }, [fresh, key]);
  useEffect(() => {
    if (count === 0) return;
    const timer = setTimeout(() => setPulsing(false), PULSE_MS);
    return () => clearTimeout(timer);
  }, [count]);
  return {
    pulse: pulsing ? (count % 2 === 1 ? "odd" : "even") : null,
    fresh,
    seen: () => {
      freshWrites.delete(key);
      setFresh(false);
    },
  };
}
