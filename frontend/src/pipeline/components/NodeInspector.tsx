import { useState, useRef, useEffect, useMemo } from "react";
import { useEditStore } from "../store/editStore";
import type { NodeState } from "../../shared/generated/NodeState";
import { FormRow } from "./InspectorPrimitives";
import { Bot, Copy, Inbox, SquareTerminal } from "lucide-react";
import { Chip, EmptyState, Field, IconButton, Section } from "../../shared/ui/kit";
import "./inspect.css";
import OutputsSection from "./nodeInspector/OutputsSection";
import { NodeTypeIcon } from "./NodeTypeIcon";
import PooledInputRow from "./PooledInputRow";
import { useHarnessCatalog } from "../../harness/store/useHarnessCatalog";
import { useAgentProfiles } from "../../settings/store/useAgentProfiles";
import { useInheritedFloor } from "../../settings/store/useInheritedFloor";
import { foldNodeIntoHarnesses } from "../../harness/model/nodeHarness";
import { useSkillBank } from "../../skill/store/useSkillBank";
import { useSkillTiers } from "../../skill/store/useSkillTiers";
import type { InheritedTier } from "../../skill/model/skillSelection";
import { usePromptAddedSkills } from "../../skill/store/usePromptAddedSkills";
import { findHarnessOption, effortOffer, resolveEditorHarness } from "../../harness/model/catalog";
import { carriesIsolation, nodeIsolation } from "../../lib/nodeIsolation";
import DestroyLoopModal from "./DestroyLoopModal";
import AgentSection from "./nodeInspector/AgentSection";
import BehaviorSection from "./nodeInspector/BehaviorSection";
import NameInput from "./nodeInspector/NameInput";
import PromptSection from "./nodeInspector/PromptSection";
import StarButton from "./nodeInspector/StarButton";
import WorkspaceSection from "./nodeInspector/WorkspaceSection";
import LiveArtifactsSection from "./nodeInspector/LiveArtifactsSection";
import { NodeConfigSections } from "./ExtensionInspectorSections";
import { derivePooledInputs } from "../../lib/derivePooledInputs";
import type { PooledInputSource } from "../../lib/derivePooledInputs";
import { carriedPorts, withCarriedPorts } from "../../lib/edgePorts";
import { requalifyWhen } from "../../lib/whenClause";
import { regionsDestroyedByEdgeRemoval } from "../../lib/loopRegions";
import type { LibraryEntry } from "../model/library";
import { useLibraryState } from "../../hooks/useLibrary";
import type { EditorNodeDef } from "../model/pipeline";
import { copyToClipboard } from "../../shared/lib/clipboard";

/** The inspector of the node selected on the canvas: its identity, type,
 *  workspace, behavior, agent, prompt, inputs and outputs. */
export default function NodeInspector({
  libraryEntries,
  onLibraryChanged,
  readOnly,
  provisioningRepository = "",
  provisioningFrozenAt,
  inheritedProvisioning,
  provisioningGitRef = "HEAD",
  runNode,
  runSkills,
}: {
  libraryEntries: LibraryEntry[];
  onLibraryChanged: () => void;
  /** #669: the Run tier's frozen skills, on a run canvas — shown as inherited. */
  runSkills?: import("../../shared/generated/SkillRef").SkillRef[];
  /** #653: the live NodeRun's projected state, on a run canvas. Its frozen
   *  `isolated_worktree` is what the Workspace section reads in run mode —
   *  where the iteration ACTUALLY works, which an edit no longer moves. */
  runNode?: NodeState | null;
  /** #339: hides the per-source input × — set for archived runs only
   * (mirrors the canvas readOnly, #315/ADR-0020). Scoped to the × alone;
   * the rest of the inspector's archived story is the #315 gap. */
  readOnly?: boolean;
  provisioningRepository?: string;
  provisioningFrozenAt?: string;
  inheritedProvisioning?: import("../../shared/generated/ScopedProvisioningRules").ScopedProvisioningRules[];
  provisioningGitRef?: string;
}) {
  const openTabs = useEditStore((s) => s.openTabs);
  const activeTabId = useEditStore((s) => s.activeTabId);
  const selection = useEditStore((s) => s.selection);
  const updateNode = useEditStore((s) => s.updateNode);
  const updatePrompt = useEditStore((s) => s.updatePrompt);
  const deleteEdge = useEditStore((s) => s.deleteEdge);
  const updateEdge = useEditStore((s) => s.updateEdge);
  const scrollToPort = useEditStore((s) => s.scrollToPort);
  const setScrollToPort = useEditStore((s) => s.setScrollToPort);

  const asideRef = useRef<HTMLElement>(null);
  const [highlightedPort, setHighlightedPort] = useState<string | null>(null);
  const [provisioningPreviewRepository, setProvisioningPreviewRepository] = useState("");
  // Pending destroy-loop confirmation (#339, mirrors EditCanvas #150): set when
  // deleting an input source would remove a bounded region's last cycle.
  const [pendingDestroy, setPendingDestroy] = useState<{
    edgeIndex: number;
    loopIds: string[];
  } | null>(null);

  useEffect(() => {
    if (!scrollToPort) return;
    const escaped = CSS.escape(scrollToPort);
    const el = asideRef.current?.querySelector(`[data-port="${escaped}"]`);
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "nearest" });
      setHighlightedPort(scrollToPort);
      const timer = setTimeout(() => setHighlightedPort(null), 1500);
      setScrollToPort(null);
      return () => clearTimeout(timer);
    }
    setScrollToPort(null);
  }, [scrollToPort, setScrollToPort]);

  const tab = openTabs.find((t) => t.id === activeTabId);
  const node = tab && selection.kind === "node" && selection.id
    ? tab.pipeline.nodes.find((n) => n.id === selection.id) ?? null
    : null;
  const promptContent = node ? (tab!.prompts[node.id] ?? "") : "";
  const syncState = useLibraryState(node, promptContent, libraryEntries);
  // #586: the harness pin's options, dynamic from `/settings` (floor ∪ descriptors,
  // each installed/not). Called before the early return so the hook order is stable.
  const harnessCatalog = useHarnessCatalog();
  const { profiles: agentProfiles } = useAgentProfiles();
  // A node with no choice still runs on its own legacy entries (a pin, or the
  // `harnesses` entry of the floor's harness): « Inherit » says so.
  const nodeHarnessEntries = node
    ? { pin_harness: node.pin_harness, harnesses: foldNodeIntoHarnesses(node) }
    : undefined;
  const inheritedAgent = useInheritedFloor(agentProfiles, nodeHarnessEntries);
  // #669/ADR-0062: the bank (names, folders) and the coarser tiers this node
  // inherits — the instance selection, the Projet owning the Run's repo when one
  // is known (run canvas), and the Run's frozen list. Called before the early
  // return so the hook order is stable.
  const { bank: skillBank } = useSkillBank();
  const { inherited: inheritedTiers } = useSkillTiers(provisioningRepository || null);
  const inheritedSkillTiers = useMemo<InheritedTier[]>(
    () =>
      runSkills && runSkills.length > 0
        ? [...inheritedTiers, { tier: "run", skills: runSkills }]
        : inheritedTiers,
    [inheritedTiers, runSkills],
  );

  // The skills the prompt's `/` completion added to this node: the « added »
  // chips of its Skills and the line under its prompt.
  const promptAdds = usePromptAddedSkills(node?.id ?? "", node?.skills ?? [], (skills) => {
    if (node) updateNode(node.id, { skills });
  });

  if (!tab || !node) return null;
  const resolvedHarness = resolveEditorHarness(node);
  const harnessOption = findHarnessOption(harnessCatalog, resolvedHarness);
  // #798: the effort picker's offer is read against the node's SELECTED model —
  // a per-model key in the served `model_efforts` is authoritative for it
  // (`[]` included), a missing key retains the harness's global efforts. When
  // the offer is authoritative, a stored effort outside it renders as an
  // unsupported passthrough — warned, kept, never silently deleted (ADR-0001).
  const effort = effortOffer(harnessOption, node.model);

  // Inputs are emergent (#149): derived from the pipeline's incoming edges,
  // not declared on the node. Same-named edges pool into one list input.
  const pooledInputs = derivePooledInputs(tab.pipeline, node.id);

  // #248: a `script` node runs deterministic bash, not an agent — so it has no
  // model, and its "prompt" is a bash body whose I/O arrives as PDO_* env vars,
  // not a prose preamble.
  const isScript = node.type === "script";
  // #653/ADR-0060: the frozen isolation of the live NodeRun, when there is one.
  // In run mode the Workspace choice becomes a *state*: a Node that changed
  // working directory under its own feet would be silent corruption, so the
  // section shows where the iteration actually works and stops being editable.
  const frozenIsolation = runNode?.isolated_worktree;
  const isolation = frozenIsolation ?? nodeIsolation(node);
  const isolationFrozen = frozenIsolation != null;

  const isInteractive = node.interactive ?? false;
  const isOrchestrator = node.orchestrator ?? false;


  // #339: delete one contributing edge of a pooled input — the canonical
  // "delete an input" since inputs are emergent (#149/ADR-0011). Last-cycle
  // deletions go through the same destroy-loop confirmation as the canvas;
  // `keepSelection` keeps the inspector open on this node.
  function handleDeleteSource(source: PooledInputSource) {
    const edgeIndex = source.edgeIndex;
    const edge = tab!.pipeline.edges[edgeIndex];
    const ports = edge ? carriedPorts(edge.source) : [];
    // #843 / ADR-0073: one incoming edge can feed SEVERAL inputs here, one per
    // carried output. Dropping one of them unticks its port; deleting the edge
    // would silently take the sibling inputs with it.
    if (ports.length > 1) {
      const next = ports.filter((p) => p !== source.port);
      updateEdge(edgeIndex, {
        source: withCarriedPorts(edge.source, next),
        when: requalifyWhen(edge.when, ports, next),
      });
      return;
    }
    const destroyed = regionsDestroyedByEdgeRemoval(tab!.pipeline, edgeIndex);
    if (destroyed.length > 0) {
      setPendingDestroy({ edgeIndex, loopIds: destroyed });
    } else {
      deleteEdge(edgeIndex, { keepSelection: true });
    }
  }

  function handleField(field: keyof EditorNodeDef, value: unknown) {
    updateNode(node!.id, { [field]: value } as Partial<EditorNodeDef>);
  }

  // A NodeRun that spawned froze its skills, an archived run takes no edit: the
  // completion still inserts, it adds nothing.
  const addPromptSkill = readOnly || runNode?.skills != null ? undefined : promptAdds.add;

  return (
    <aside ref={asideRef} className="ei" data-testid="node-inspector">
      <div className="ei-bar">
        <span className="ei-bar__title">
          <NodeTypeIcon type={node.type} size={14} />
          <span className="ei-trunc" title={node.name || node.id}>
            {node.name || node.id}
          </span>
          <span className="ei-bar__sub">{node.id}</span>
        </span>
        <span className="ei-bar__actions">
          <StarButton
            syncState={syncState}
            node={node}
            prompt={promptContent}
            onLibraryChanged={onLibraryChanged}
            updateNodeFn={(updates) => updateNode(node.id, updates)}
            updatePromptFn={(content) => updatePrompt(node.id, content)}
          />
        </span>
      </div>

      <Section title="Node">
        <FormRow label="Id">
          <span className="ei-line">
            <span className="d-mono ei-trunc" title={node.id}>
              {node.id}
            </span>
            <IconButton icon={Copy} size="sm" label="Copy id" onClick={() => void copyToClipboard(node.id)} />
          </span>
        </FormRow>
        <Field label="Name">
          <NameInput
            key={node.id}
            value={node.name ?? ""}
            placeholder={node.id}
            onCommit={(v) => handleField("name", v || null)}
          />
        </Field>
        {/* Type — #653/ADR-0060: there is one agentic type, so this is a static
            label like `script` already was. The working-directory choice lives
            in Worktree below. */}
        <FormRow label="Type">
          <span data-testid={isScript ? "script-type-label" : "agent-type-label"} title={isScript ? "Deterministic bash" : node.type}>
            <Chip icon={isScript ? SquareTerminal : Bot}>{isScript ? "Script" : node.type === "agent" ? "Agent" : node.type}</Chip>
          </span>
        </FormRow>

        {/* Worktree — #653/ADR-0060: where this Node's NodeRun works, a pair of
            named places, the resolved path under it. Absent on Start/End: a
            greyed control invites you to look for the way to un-grey it. */}
        {carriesIsolation(node.type) && isolation !== null && (
          <WorkspaceSection
            node={node}
            isolation={isolation}
            isolationFrozen={isolationFrozen}
            readOnly={readOnly}
            runNode={runNode}
            provisioningPreviewRepository={provisioningPreviewRepository}
            setProvisioningPreviewRepository={setProvisioningPreviewRepository}
            provisioningRepository={provisioningRepository}
            provisioningFrozenAt={provisioningFrozenAt}
            inheritedProvisioning={inheritedProvisioning}
            provisioningGitRef={provisioningGitRef}
            handleField={handleField}
          />
        )}

        <BehaviorSection
          node={node}
          isScript={isScript}
          readOnly={readOnly}
          runNode={runNode}
          handleField={handleField}
          pipelineId={tab.id}
          inRun={tab.scope === "run"}
        />
      </Section>

      {!isScript && (
        <Section title="Agent">
          <AgentSection
            node={node}
            readOnly={readOnly}
            runNode={runNode}
            handleField={handleField}
            harnessCatalog={harnessCatalog}
            agentProfiles={agentProfiles}
            inheritedAgent={inheritedAgent}
            skillBank={skillBank}
            inheritedSkillTiers={inheritedSkillTiers}
            resolvedHarness={resolvedHarness}
            harnessOption={harnessOption}
            effort={effort}
            addedSkills={promptAdds.added}
          />
        </Section>
      )}

      <PromptSection
        nodeId={node.id}
        isScript={isScript}
        isInteractive={isInteractive}
        isOrchestrator={isOrchestrator}
        templateUsagePrompt={isInteractive && !isScript && !!node.interface_template?.prompt?.trim()}
        promptContent={promptContent}
        updatePrompt={updatePrompt}
        skillBank={skillBank}
        ownSkills={node.skills ?? []}
        inheritedSkillTiers={inheritedSkillTiers}
        onAddSkill={addPromptSkill}
        lastAddedSkill={promptAdds.added[promptAdds.added.length - 1]?.name ?? null}
      />

      {/* Outputs — declared: the node's production contract (CONTEXT.md § Node). */}
      <OutputsSection
        node={node}
        pipeline={tab.pipeline}
        highlightedPort={highlightedPort}
        onChange={(outputs) => updateNode(node.id, { outputs })}
      />

      {/* ADR-0089: the live artifacts, apart from the outputs — never checked,
          never wired. Only a node that runs something publishes any. */}
      {carriesIsolation(node.type) && (
        <LiveArtifactsSection
          live={node.live_artifacts ?? []}
          free={node.free_live_artifacts === true}
          allowInstructions={node.type === "agent"}
          readOnly={readOnly}
          onChange={(updates) => updateNode(node.id, updates)}
        />
      )}

      {/* ADR-0081 (#31): the `node/config` sections of the extensions. */}
      <NodeConfigSections
        nodeId={node.id}
        nodeName={node.name ?? null}
        pipelineId={tab.id}
        pipelineName={tab.pipeline.name}
        readOnly={readOnly === true || tab.scope === "run"}
        ownSkills={node.skills}
        frozenSkills={runNode?.skills}
      />

      {/* Inputs — emergent (#149): derived from incoming edges, read-only.
          Same-named edges pool into one logical list input that spells out
          every contributing source node (e.g. `review ← sec-reviewer,
          perf-reviewer`). The node declares no inputs. */}
      <Section title="Inputs" count={pooledInputs.length} flush>
        {pooledInputs.length === 0 ? (
          <div title="Wire an output into this node to create one">
            <EmptyState icon={Inbox} layout="row">
              Not wired
            </EmptyState>
          </div>
        ) : (
          pooledInputs.map((input, i) => (
            <PooledInputRow
              key={input.name}
              input={input}
              highlighted={highlightedPort === input.name}
              isLast={i === pooledInputs.length - 1}
              onDeleteSource={readOnly ? undefined : handleDeleteSource}
            />
          ))
        )}
      </Section>

      <DestroyLoopModal
        open={pendingDestroy != null}
        loopIds={pendingDestroy?.loopIds ?? []}
        onClose={() => setPendingDestroy(null)}
        onConfirm={() => {
          if (pendingDestroy) deleteEdge(pendingDestroy.edgeIndex, { keepSelection: true });
          setPendingDestroy(null);
        }}
      />
    </aside>
  );
}
