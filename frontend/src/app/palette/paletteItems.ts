/**
 * The core's rows of the command field: its commands (New run, Set up starter pipelines…, Stats,
 * Settings, Customize appearance, the Theme, the Dark mode and Compact nodes…), its Support
 * group (Report a bug…), its Runs, Pipelines and Triggers, and the gestures
 * on the selected item (a Run's Pause, Resume, Retry all; a node's Approve,
 * « Auto-approve when ready », Retry and Stop), a refused one greyed with the refusal's sentence (CORE-42, CORE-205). And
 * the extensions' Actions, as rows.
 */

import {
  Bug,
  CircleCheck,
  CircleQuestionMark,
  Copy,
  LockOpen,
  FoldVertical,
  History,
  LayoutTemplate,
  MousePointerClick,
  Palette,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Square,
  SquareChevronRight,
  SunMoon,
  Workflow,
  Zap,
} from "lucide-react";
import { i18n } from "../../i18n";
import { iconOf } from "../../shared/extensions/useActions";
import { runCommand } from "../../shared/extensions/commands";
import type { PaletteAction } from "../../shared/extensions/palette";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { isRefusal, toastRefusal } from "../../shared/authorization/refusal";
import { errorAlreadyShown } from "../../shared/http/operations";
import { copyToClipboard } from "../../shared/lib/clipboard";
import { toast } from "../../shared/ui/toast";
import { SettingsIcon, StatsIcon } from "../../shared/ui/brand/AccentIcons";
import { killNode, pauseRun, resumeRun, retryAll } from "../../run/api/commands";
import { stopNode } from "../../run/api/nodes";
import { relaunchNode } from "../../run/store/relaunchNode";
import { retryConfirmation } from "../../run/store/retryConfirmation";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import { markNodeDone, releaseNodeCompletion } from "../../run/api/completion";
import { whyNotOnNode, whyNotOnRun, type GestureRights, type NodeGesture, type RunGesture } from "../../run/model/runGestures";
import { RETRYABLE, isMarkCompletable, retryVerb } from "../../run/model/nodeStatus";
import { nodeGestureConfirmation } from "../../run/model/nodeGestureConfirmation";
import { APPROVE_LABEL, AUTO_APPROVE_ARMED, AUTO_APPROVE_LABEL, approveWaitReason } from "../../run/model/approve";
import type { Icon } from "../../shared/ui/kit";
import type { ThemeChoice, Theme } from "../../lib/theme";
import type { BuildInput, Lead, PaletteItem } from "./paletteModel";
import type { PaletteHost, PaletteSelection } from "./paletteHost";
import type { PaletteConfirm } from "./paletteStore";

export const GROUP_ICONS: BuildInput["icons"] = {
  selection: MousePointerClick,
  recent: History,
  commands: SquareChevronRight,
  runs: Play,
  pipelines: Workflow,
  triggers: Zap,
  support: CircleQuestionMark,
};

export interface CoreContext {
  host: PaletteHost;
  pipelines: PipelineListEntry[];
  openPipeline: (id: string) => void;
  appearance: ThemeChoice;
  setTheme: (theme: Theme) => void;
  toggleMode: () => void;
  compactNodes: boolean;
  toggleCompactNodes: () => void;
}

const icon = (glyph: Icon): Lead => ({ kind: "icon", icon: glyph });

/** The core's commands, Runs, Pipelines and Triggers. */
export function coreItems({ host, pipelines, openPipeline, appearance, setTheme, toggleMode, compactNodes, toggleCompactNodes }: CoreContext): PaletteItem[] {
  const items: PaletteItem[] = [];
  const command = (id: string, label: string, glyph: Icon, run: () => void, extra: Partial<PaletteItem> = {}) =>
    items.push({ id: `cmd:${id}`, group: "commands", label, lead: icon(glyph), run, command: true, ...extra });
  if (host.newRun) command("new-run", "New run", Plus, host.newRun, { disabledReason: host.newRunRefused });
  if (host.setupStarterPipelines) {
    // Its Run is created as New run's: greyed for the same reason.
    command("setup-starter-pipelines", i18n.t("starterSetup.open", { ns: "pipeline" }), LayoutTemplate, host.setupStarterPipelines, {
      meta: i18n.t("palette.setupStarterPipelinesMeta", { ns: "app" }),
      disabledReason: host.newRunRefused,
    });
  }
  if (host.newTrigger) command("new-trigger", "New trigger", Zap, host.newTrigger);
  if (host.openStats) command("stats", "Stats", StatsIcon, host.openStats);
  if (host.openSettings) command("settings", "Settings", SettingsIcon, host.openSettings);
  if (host.openAppearance) {
    command("appearance", "Customize appearance", Palette, host.openAppearance, { meta: "settings theme compact hide" });
  }
  // ADR-0093: one row per Theme, and the Dark mode switch; each checked while it holds.
  command("theme-acogni", "Theme: Acogni", Palette, () => setTheme("acogni"), { checked: appearance.theme === "acogni" });
  command("theme-classic", "Theme: Classic", Palette, () => setTheme("classic"), { checked: appearance.theme === "classic" });
  command("dark-mode", "Dark mode", SunMoon, toggleMode, { checked: appearance.mode === "dark" });
  command("compact-nodes", "Compact nodes", FoldVertical, toggleCompactNodes, { checked: compactNodes });
  if (host.reportBug) {
    command("report-bug", "Report a bug…", Bug, host.reportBug, { group: "support", meta: "issue github support" });
  }
  for (const run of host.runs) {
    items.push({
      id: `run:${run.run_id}`,
      group: "runs",
      label: run.name || run.run_id,
      meta: [run.pipeline_name, run.run_id].join(" "),
      lead: { kind: "run", status: run.stalled ? "stalled" : run.status },
      recent: { kind: "run", id: run.run_id },
      run: () => host.openRun(run.run_id),
    });
  }
  for (const pipeline of pipelines) {
    items.push({
      id: `pipeline:${pipeline.id}`,
      group: "pipelines",
      label: pipeline.name,
      lead: icon(Workflow),
      recent: { kind: "pipeline", id: pipeline.id },
      run: () => openPipeline(pipeline.id),
    });
  }
  for (const trigger of host.triggers) {
    items.push({
      id: `trigger:${trigger.id}`,
      group: "triggers",
      label: trigger.name,
      meta: trigger.pipeline_name,
      lead: icon(Zap),
      recent: { kind: "trigger", id: trigger.id },
      run: () => host.openTrigger(trigger.id),
    });
  }
  return items;
}

const LIVE = new Set(["running", "awaiting_user"]);
const NODE_STOPPABLE = new Set(["running", "stale", "awaiting_user"]);

/** What a contextual row shows of the selected item. */
export function selectionEntity(selection: PaletteSelection): PaletteItem["entity"] {
  switch (selection.kind) {
    case "run":
      return { label: selection.run.name || selection.run.id, lead: { kind: "run", status: selection.run.status } };
    case "node":
      return { label: selection.node.name || selection.node.id, lead: { kind: "node", status: selection.node.status } };
    case "trigger":
      return { label: selection.trigger.name, lead: icon(Zap) };
    case "pipeline":
      return { label: selection.pipeline.name, lead: icon(Workflow) };
  }
}

/**
 * The core's gestures on the selected item the caller may make: on a node,
 * Approve and « Auto-approve when ready » (exactly where the Inspector's
 * Approve ▾ offers them, greyed as it greys), Retry and Stop; on its Run (or a
 * selected Run), Pause, Resume, Retry all and Copy run id. `missing`: the
 * outputs the selected node has not written yet, `null` until they are read.
 */
export function selectionItems(
  selection: PaletteSelection | null,
  rights: GestureRights,
  confirm: (request: PaletteConfirm) => void,
  openRun: (runId: string) => void,
  missing: readonly string[] | null = [],
): PaletteItem[] {
  if (!selection || (selection.kind !== "run" && selection.kind !== "node")) return [];
  const entity = selectionEntity(selection);
  const items: PaletteItem[] = [];
  const add = (id: string, label: string, glyph: Icon, run: () => void, extra: Partial<PaletteItem> = {}) =>
    items.push({ id: `sel:${id}`, group: "selection", label, lead: icon(glyph), entity, command: true, run, ...extra });
  const runId = selection.run.id;
  const runStatus = selection.run.status;

  if (selection.kind === "node") {
    const { node } = selection;
    const whyNode = (gesture: NodeGesture) => ({ disabledReason: whyNotOnNode(rights, runId, node.id, gesture) });
    if (isMarkCompletable(node.status, runStatus)) {
      // CORE-205's sentence wins over the outputs, as on the button.
      const refusedApprove = whyNode("mark_node_done").disabledReason;
      add("node-done", APPROVE_LABEL, CircleCheck, () => void approve(runId, node.id, node.iter), {
        disabledReason: refusedApprove ?? approveWaitReason(missing),
      });
      if (node.releasable) {
        const refusedRelease = whyNode("release_completion").disabledReason;
        add("node-auto-approve", AUTO_APPROVE_LABEL, LockOpen, () => void autoApprove(runId, node.id, node.iter), {
          checked: node.released === true,
          // Armed: checked and inert, as the menu entry.
          disabledReason: node.released ? AUTO_APPROVE_ARMED : refusedRelease,
        });
      }
    }
    if (RETRYABLE.has(node.status) && runStatus !== "paused" && runStatus !== "halted" && runStatus !== "archived") {
      add("node-retry", retryVerb(node.retryStatus ?? node.status, node.failureReason, "Retry"), RotateCcw, () => void askRetry(runId, node, confirm), whyNode("retry"));
    }
    if (NODE_STOPPABLE.has(node.status)) {
      // CORE-206: asked first, in the window the node panel opens: a stale
      // node's Stop is its stale banner's (kill, marks it failed).
      const nodeName = node.name || node.id;
      const stale = node.status === "stale";
      const gesture = nodeGestureConfirmation({ gesture: stale ? "kill_stale" : "stop", status: node.status, nodeName });
      const stop = () =>
        void (stale ? killNode(runId, node.id, node.iter) : stopNode(runId, node.id)).catch(report);
      add("node-stop", "Stop", Square, () => (gesture ? confirm({ gesture, target: nodeName, run: stop }) : stop()), {
        danger: true,
        ...whyNode(stale ? "kill_node" : "stop"),
      });
    }
  }
  const whyRun = (gesture: RunGesture) => ({ disabledReason: whyNotOnRun(rights, runId, gesture) });
  if (LIVE.has(runStatus)) {
    add("run-pause", "Pause", Pause, () => void pauseRun(runId).catch(report), whyRun("pause_run"));
  }
  if (runStatus === "paused") {
    add("run-resume", "Resume", Play, () => void resumeRun(runId).catch(report), whyRun("resume_run"));
  }
  if (runStatus === "failed" || runStatus === "halted") {
    add(
      "run-retry-all",
      "Retry all",
      RotateCcw,
      () =>
        confirm({
          title: "Retry all nodes?",
          consequence: "Archives this run",
          target: runId,
          actionLabel: "Retry all",
          run: () =>
            void retryAll(runId).then(
              ({ run_id }) => openRun(run_id),
              report,
            ),
        }),
      whyRun("retry_all"),
    );
  }
  add("run-copy-id", "Copy run id", Copy, () =>
    void copyToClipboard(runId).then((ok) =>
      ok ? toast("Run id copied") : toast("The clipboard is not available", "error"),
    ),
  );
  return items;
}

/**
 * A node's Retry: asked first, in the window the node panel opens, when it
 * ends a live session or resets downstream nodes with artifacts (CORE-206).
 */
async function askRetry(
  runId: string,
  node: { id: string; name?: string | null; status: NodeStatus; failureReason?: string | null; retryStatus?: NodeStatus },
  confirm: (request: PaletteConfirm) => void,
) {
  const nodeName = node.name || node.id;
  const retry = () => void relaunchNode(runId, node.id).catch(report);
  try {
    const gesture = await retryConfirmation({
      runId,
      nodeId: node.id,
      status: node.retryStatus ?? node.status,
      nodeName,
      failureReason: node.failureReason,
    });
    if (gesture) confirm({ gesture, target: nodeName, run: retry });
    else retry();
  } catch (e) {
    report(e);
  }
}

/** A node's Approve: its refusal (missing outputs…) said in a toast. */
async function approve(runId: string, nodeId: string, iter: number) {
  try {
    const outcome = await markNodeDone(runId, nodeId, iter);
    if (outcome.kind === "refused") toast(outcome.message, "error");
  } catch (e) {
    report(e);
  }
}

/** A node's « Auto-approve when ready »: armed in a toast, its refusal too. */
async function autoApprove(runId: string, nodeId: string, iter: number) {
  try {
    const outcome = await releaseNodeCompletion(runId, nodeId, iter);
    if (outcome.kind === "refused") toast(outcome.message, "error");
    else toast("Auto-approve armed: the agent completes when ready");
  } catch (e) {
    report(e);
  }
}

/** A gesture that failed: its refusal, or its error, in a toast. */
function report(e: unknown) {
  // Its operation already said it (the HTTP client's toast).
  if (errorAlreadyShown(e)) return;
  if (isRefusal(e)) toastRefusal(e);
  else toast(e instanceof Error ? e.message : String(e), "error");
}

/** An extension's Action as a row: global in its extension's group, contextual in the selection's. */
export function actionItem(action: PaletteAction, selection: PaletteSelection | null): PaletteItem {
  const { element, context } = action;
  const { extension, contribution } = element;
  const contextual = action.entity !== null;
  return {
    id: `act:${element.key}${contextual ? `:${action.entity!.id}` : ""}`,
    group: contextual ? "selection" : `ext:${extension.id}`,
    label: contribution.label,
    lead: { kind: "extension", url: iconOf(element) ?? null, label: contribution.label },
    entity: contextual && selection ? selectionEntity(selection) : undefined,
    extension: { id: extension.id, name: extension.name },
    counter: (!contextual && contribution.counter) || undefined,
    command: true,
    disabledReason: action.refused,
    run: () => void runCommand(element, context),
  };
}
