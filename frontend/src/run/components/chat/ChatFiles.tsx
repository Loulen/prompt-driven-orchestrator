import { useState } from "react";
import { Circle } from "lucide-react";
import { Section, Segmented } from "../../../shared/ui/kit";
import type { FileInfo, PortIO } from "../../api/nodes";
import type { PortType } from "../../../shared/generated/PortType";
import { useChatFiles, type FilesScope } from "../../model/useChatFiles";
import MarkdownArtifactModal from "../MarkdownArtifactModal";
import PortRow from "../nodeDetail/PortRow";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { producedFiles } from "../../model/chatWork";
import ChatLiveRow from "./ChatLiveRow";

/**
 * The Files of the current node in Mode Chat (CORE-463, design Fi2): Inputs,
 * Outputs and its live artifacts (CORE-490), Current (this iteration) or All
 * (every iteration). An output the node has not written yet shows dashed,
 * « expected ». A live artifact's row pulses at each write and opens in the
 * enlarged panel; the thread only shows the ones carrying a component.
 */
export default function ChatFiles({
  runId,
  nodeId,
  iter,
  live,
}: {
  runId: string;
  nodeId: string;
  iter: number;
  live: boolean;
}) {
  const [scope, setScope] = useState<FilesScope>("current");
  const { inputs, outputs, live: liveArtifacts } = useChatFiles(runId, nodeId, iter, scope, live);
  const [open, setOpen] = useState<{ port: string; type: PortType; files: FileInfo[] } | null>(null);
  const onOpen = (port: PortIO) => () =>
    setOpen({ port: port.port, type: port.port_type ?? "markdown", files: port.files });
  const onOpenLive = (artifact: LiveArtifactIO) => () =>
    setOpen({ port: artifact.name, type: artifact.port_type, files: producedFiles(artifact) });

  return (
    <section className="chat-files" aria-label="Files" data-testid="chat-files">
      <header className="chat-files__head">
        <h3 className="chat-path__title">Files</h3>
        <Segmented<FilesScope>
          label="Files shown"
          size="sm"
          value={scope}
          onChange={setScope}
          items={[
            { value: "current", label: "Current", title: "This iteration's files" },
            { value: "all", label: "All", title: "The files of every iteration" },
          ]}
        />
      </header>
      <Section title="Inputs" count={inputs.length} flush>
        <div className="ri-ports" data-testid="chat-files-inputs">
          {inputs.map((p) => (
            <PortRow key={p.port} port={p} kind="input" runId={runId} nodeId={nodeId} onOpen={onOpen(p)} />
          ))}
        </div>
      </Section>
      <Section
        title="Outputs"
        count={outputs.length}
        flush
      >
        <div className="ri-ports" data-testid="chat-files-outputs">
          {outputs.map((p) =>
            p.files.some((f) => f.exists) ? (
              <PortRow
                key={p.port}
                port={p}
                kind="output"
                runId={runId}
                nodeId={nodeId}
                showFrontmatter
                onOpen={onOpen(p)}
              />
            ) : (
              <div key={p.port} className="chat-files__expected" data-testid="chat-file-expected" data-port={p.port}>
                <Circle size={14} strokeWidth={1.5} aria-hidden="true" />
                <span className="chat-files__name" title={p.port}>
                  {p.port}
                </span>
                <span className="chat-files__tag">expected</span>
              </div>
            ),
          )}
        </div>
      </Section>
      {liveArtifacts.length > 0 && (
        <Section title="Live artifacts" count={liveArtifacts.length} flush>
          <div className="ri-ports" data-testid="chat-files-live">
            {liveArtifacts.map((a) => (
              <ChatLiveRow key={`${a.name}\n${a.path}`} runId={runId} artifact={a} onOpen={onOpenLive(a)} />
            ))}
          </div>
        </Section>
      )}
      {open && (
        <MarkdownArtifactModal
          runId={runId}
          portName={open.port}
          portType={open.type}
          source={{ kind: "static", files: open.files }}
          onClose={() => setOpen(null)}
        />
      )}
    </section>
  );
}
