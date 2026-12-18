/**
 * The Sélection (CONTEXT.md, ADR « l'adresse suit la Sélection »): what the
 * active tab of the canvas shows, and nothing else. It drives the one row
 * highlighted across the lists, the Run the Presence is on, and the address.
 * Pure: the shell derives it from the editor's active tab at each render.
 */

import type { OpenPipeline } from "../pipeline/store/editState";
import { formatPageLink, parsePageLink } from "../platform/model/mountedPage";
import { formatPipelineLink, formatRunLink, parsePipelineLink, parseRunLink } from "../shared/extensions/deepLink";

export type Selection =
  /** The home: no tab active, or a mounted page's tab in the centre. */
  | { kind: "home" }
  | { kind: "run"; runId: string }
  | { kind: "pipeline"; scope: string; id: string }
  /** The Pipeline a Trigger opened: the Trigger is the one selected. */
  | { kind: "trigger"; triggerId: string; scope: string; pipelineId: string }
  /** Another document (a pipeline's version): no row, no address of its own. */
  | { kind: "document"; tabId: string };

export const HOME: Selection = { kind: "home" };

export interface SelectionSources {
  /** The active tab of the canvas, if any. */
  activeTab: OpenPipeline | null | undefined;
  /** The mounted page whose tab is the one shown in the centre, if any. */
  shownPage: string | null;
  /** The Trigger selected in its list, and the tab it opened. */
  triggerId: string | null;
  triggerTabId: string | null;
}

/** The Sélection the shell shows. */
export function selectionOf({ activeTab, shownPage, triggerId, triggerTabId }: SelectionSources): Selection {
  if (shownPage != null) return HOME;
  // A Trigger stays selected until the canvas moves elsewhere (the shell then
  // clears it), its Pipeline's tab opening or not.
  if (triggerId) {
    const tab = activeTab && activeTab.id === triggerTabId ? activeTab : null;
    return { kind: "trigger", triggerId, scope: tab?.scope ?? "instance", pipelineId: triggerTabId ?? "" };
  }
  if (!activeTab) return HOME;
  if (activeTab.scope === "run") return activeTab.runId ? { kind: "run", runId: activeTab.runId } : HOME;
  if (activeTab.version) return { kind: "document", tabId: activeTab.id };
  return { kind: "pipeline", scope: activeTab.scope, id: activeTab.id };
}

/** The Run selected, if the Sélection is one: its row is highlighted, the Presence is on it. */
export function selectedRunOf(selection: Selection): string | null {
  return selection.kind === "run" ? selection.runId : null;
}

/**
 * The Run the extensions are given (their context): the Run of the Sélection,
 * once its state is the one loaded; none when the Sélection names something
 * else (a Pipeline, a Trigger, the home). A mounted page's tab in the centre
 * keeps the Run it was opened over.
 */
export function contextRunOf<R extends { run_id: string }>(
  selection: Selection,
  run: R | null,
  pageShown: boolean,
): R | null {
  if (!run) return null;
  if (selection.kind === "run") return selection.runId === run.run_id ? run : null;
  return selection.kind === "home" && pageShown ? run : null;
}

/** The Pipeline whose row is highlighted: not when a Trigger opened it (the Trigger's is). */
export function selectedPipelineOf(selection: Selection): string | null {
  return selection.kind === "pipeline" ? selection.id : null;
}

/** The Trigger whose row is highlighted. */
export function selectedTriggerOf(selection: Selection): string | null {
  return selection.kind === "trigger" ? selection.triggerId : null;
}

/**
 * The address of the Sélection: its deep link, `""` (the bare address) for the home. A
 * mounted page's tab shown (`shownPage`) names that page (`#/pages/<name>`): a reload
 * opens it again, though it selects nothing.
 */
export function addressOf(selection: Selection, shownPage: string | null = null): string {
  if (shownPage) return formatPageLink(shownPage);
  switch (selection.kind) {
    case "run":
      return formatRunLink(selection.runId);
    case "pipeline":
      return formatPipelineLink(selection.scope, selection.id);
    case "trigger":
      return selection.pipelineId ? formatPipelineLink(selection.scope, selection.pipelineId) : "";
    default:
      return "";
  }
}

/** Whether `hash` is the bare address (the home's). */
export function isBareAddress(hash: string): boolean {
  return hash === "" || hash === "#" || hash === "#/";
}

/**
 * Whether the address bar (`hash`) already says `address`: the same link, or a
 * link toward a node of the Run selected (`#/runs/<run>/nodes/…` stays).
 */
export function addressShows(hash: string, address: string): boolean {
  if (isBareAddress(address)) return isBareAddress(hash);
  const page = parsePageLink(address);
  if (page) return parsePageLink(hash) === page;
  const run = parseRunLink(address);
  if (run) return parseRunLink(hash) === run;
  const pipeline = parsePipelineLink(address);
  const shown = parsePipelineLink(hash);
  return pipeline != null && shown != null && pipeline.scope === shown.scope && pipeline.id === shown.id;
}

/**
 * The address of the Sélection `address` under a link that gives the address
 * bar back to the screen it was followed from: the address it was followed
 * from (`from`) when that one says the Sélection (a node's link,
 * `#/runs/<id>/nodes/<node>`, keeps its node), else `address`.
 */
export function addressUnder(from: string | null, address: string): string {
  return from !== null && addressShows(from, address) ? from : address;
}
