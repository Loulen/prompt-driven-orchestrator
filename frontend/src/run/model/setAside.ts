/**
 * A Run set aside (ADR-0133): its sessions stopped while its nodes wait for a
 * person, its place on its Runner given back. What each surface says of it, in
 * words: the line above the canvas, the Runs list, the node's card, banners and
 * Conversation. Pure: no store, no request.
 */

import type { LastResume } from "../../shared/generated/LastResume";
import type { NodeState } from "../../shared/generated/NodeState";
import type { SetAside } from "../../shared/generated/SetAside";
import type { SetAsidePhase } from "../../shared/generated/SetAsidePhase";
import type { StatusTone } from "../../shared/ui/kit";
import { ordinal } from "./runStatus";

/** « 16:42 »: the hour and minute of `iso`, local time, 24 h. */
export function clockOf(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** How the Runner it gave its place back to reads. */
export function givenBackRunner(setAside: SetAside): string {
  return setAside.runner_name ?? setAside.runner ?? "its Runner";
}

/** How the Runner its Reprise goes to reads. */
export function resumingRunner(setAside: SetAside): string {
  return setAside.resuming_on ?? "a Runner";
}

/** Where the Run stands, `null` when it is on its Runner. */
export function setAsidePhase(run: { set_aside?: SetAside } | null | undefined): SetAsidePhase | null {
  return run?.set_aside?.phase ?? null;
}

/**
 * Whether this node shows as set aside: marked so, in a Run set aside whose
 * Reprise is not under way (while it resumes, the node is on its way back).
 */
export function nodeShowsSetAside(
  node: Pick<NodeState, "set_aside"> | null | undefined,
  setAside: SetAside | null | undefined,
): boolean {
  return node?.set_aside === true && setAside != null && setAside.phase !== "resuming";
}

/** « 1 node awaits you », « 2 nodes await you ». */
export function awaitingNodes(count: number): string {
  return count === 1 ? "1 node awaits you" : `${count} nodes await you`;
}

/** « · 1st in line », or nothing when the rank is unknown. */
function inLine(rank: number | undefined): string {
  return rank ? ` · ${ordinal(rank)} in line` : "";
}

/** The Run keeps at least one answer until its sessions are back. */
function keepsAnswer(setAside: SetAside): boolean {
  return (setAside.answers?.length ?? 0) > 0;
}

/** Why it waits for a Runner: what PDO knows, else that every one is full (`full`). */
function waitsBecause(setAside: SetAside, full = "every Runner that carries it is full"): string {
  return setAside.waits_because ?? full;
}

/** `text`, its first letter in capital. */
function sentence(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** The line above a Run's canvas: its words, its tone and its mark. */
export interface SetAsideLine {
  tone: StatusTone;
  icon: "moon" | "hourglass" | "spinner";
  text: string;
  title: string;
}

/**
 * What its Reprise brings back: its conversation always; its files unless it
 * has no repository and resumes on another Runner than the one it left.
 */
function comesBack(setAside: SetAside): string {
  const elsewhere = setAside.resuming_on !== givenBackRunner(setAside);
  return setAside.no_repo && elsewhere
    ? "its conversation comes back, its folder is empty there"
    : "its conversation and its files come back";
}

/** The tooltip of what is set aside: why it stopped, and what an answer brings back. */
export function setAsideTip(setAside: SetAside | null | undefined): string {
  const back = setAside?.no_repo
    ? `with its conversation; without a repository, its files come back only on ${givenBackRunner(setAside)}`
    : "with its conversation and its files";
  return `Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, ${back}.`;
}

export function setAsideCanvasLine(setAside: SetAside | null | undefined, nodeCount: number): SetAsideLine | null {
  if (!setAside) return null;
  switch (setAside.phase) {
    case "set_aside":
      return {
        tone: "skipped",
        icon: "moon",
        text: `Set aside since ${clockOf(setAside.since)} · ${awaitingNodes(Math.max(1, nodeCount))} · it takes no place; an answer resumes it`,
        title: setAsideTip(setAside),
      };
    case "resuming":
      return {
        tone: "running",
        icon: "spinner",
        text: `Resuming on ${resumingRunner(setAside)}…`,
        title: `${sentence(comesBack(setAside))}, in about 20 s.`,
      };
    case "waiting":
      return {
        tone: "skipped",
        icon: "hourglass",
        text: `Waiting for a Runner to resume${inLine(setAside.queue_rank)}${keepsAnswer(setAside) ? " · your answer is kept" : ""}`,
        title: `${sentence(waitsBecause(setAside))}. It resumes first, ahead of the new Runs.`,
      };
  }
}

/** The second line of its row in the Runs list. */
export function setAsideListLine(setAside: SetAside): string {
  switch (setAside.phase) {
    case "set_aside":
      return "set aside · awaits you · no place taken";
    case "waiting":
      return setAside.queue_rank
        ? `waiting for a Runner to resume · ${ordinal(setAside.queue_rank)}`
        : "waiting for a Runner to resume";
    case "resuming":
      return `resuming on ${resumingRunner(setAside)}…`;
  }
}

/** The tooltip of the « set aside · awaiting you » line of a node's card. */
export function setAsideCardTip(setAside: SetAside): string {
  return `Set aside at ${clockOf(setAside.since)} · its place on ${givenBackRunner(setAside)} given back · an answer resumes it`;
}

/** A banner of the node panel. */
export interface SetAsideBannerText {
  tone: StatusTone;
  title: string;
  text: string;
  /** The Resume button: only while it is set aside. */
  resume: boolean;
}

export function setAsideBanner(setAside: SetAside): SetAsideBannerText {
  switch (setAside.phase) {
    case "set_aside":
      return {
        tone: "skipped",
        title: "Set aside",
        text: `its session stopped at ${clockOf(setAside.since)} and gave its place on ${givenBackRunner(setAside)} back · an answer resumes it here or on another Runner`,
        resume: true,
      };
    case "resuming":
      return {
        tone: "running",
        title: `Resuming on ${resumingRunner(setAside)}`,
        text: `${comesBack(setAside)} · about 20 s · your answer goes in once it is back`,
        resume: false,
      };
    case "waiting":
      return {
        tone: "skipped",
        title: `Waiting for a Runner to resume${inLine(setAside.queue_rank)}`,
        text: `${waitsBecause(setAside)}${keepsAnswer(setAside) ? " · your answer is kept" : " · it resumes first"}`,
        resume: false,
      };
  }
}

/** PDO's lines in a set-aside node's Conversation, and the answer it keeps. */
export interface SetAsideThread {
  /** « set aside at 16:42 · … », first. */
  setAside: string;
  /** The person's answer kept for this node's iteration, when there is one. */
  answer: string | null;
  /** Where its Reprise stands, after the answer. */
  phase: string | null;
}

export function setAsideThread(setAside: SetAside, nodeId: string, iter: number): SetAsideThread {
  const answer = setAside.answers?.find((a) => a.node_id === nodeId && a.iter === iter)?.text ?? null;
  const head = `set aside at ${clockOf(setAside.since)} · its place on ${givenBackRunner(setAside)} is free · your answer resumes it`;
  switch (setAside.phase) {
    case "set_aside":
      return { setAside: head, answer, phase: setAside.refusal ? `resume refused: ${setAside.refusal}` : null };
    case "resuming":
      return {
        setAside: head,
        answer,
        phase: `resuming on ${resumingRunner(setAside)}${answer ? " · your answer is delivered once the agent is back" : "…"}`,
      };
    case "waiting":
      return {
        setAside: head,
        answer,
        phase: `${waitsBecause(setAside, "no free place on a Runner that carries it")}${inLine(setAside.queue_rank)}${answer ? " · your answer is kept" : ""}`,
      };
  }
}

/** « resumed on aws-2 at 17:10 (was on aws-1) · 18 s · … », for a node it resumed. */
export function resumedLine(lastResume: LastResume | null | undefined, nodeId: string): string | null {
  if (!lastResume) return null;
  if (lastResume.nodes?.length && !lastResume.nodes.includes(nodeId)) return null;
  const to = lastResume.runner_name ?? "its Runner";
  const from = lastResume.from_name && lastResume.from_name !== lastResume.runner_name ? ` (was on ${lastResume.from_name})` : "";
  const took = lastResume.took_ms != null ? ` · ${Math.max(1, Math.round(lastResume.took_ms / 1000))} s` : "";
  const back = lastResume.folder_empty ? "its conversation came back, its folder is empty" : "its conversation and its files came back";
  return `resumed on ${to} at ${clockOf(lastResume.at)}${from}${took} · ${back}`;
}
