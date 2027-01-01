import { create } from "zustand";
import type { AgentChoice } from "../../shared/generated/AgentChoice";
import type { SupportAgentView } from "../../shared/generated/SupportAgentView";
import type { SupportChange } from "../../shared/generated/SupportChange";
import type { SupportStatusResponse } from "../../shared/generated/SupportStatusResponse";
import { refusalSentence } from "../../shared/authorization/refusal";
import { ApiError } from "../../shared/http/client";
import { toast } from "../../shared/ui/kit";
import {
  askSupportAgent,
  closeSupportAgent,
  fetchSupportAgent,
  keepSupportAgent,
  openSupportAgent,
  resumeSupportAgent,
} from "../api/support";
import { answerSeenKey, hasNewAnswer, readSeenAnswer, writeSeenAnswer } from "../model/supportAgent";

/** « Still there? », asked: when the agent closes on this tab's clock, and
 *  after how long without input it was asked. */
export interface StillThere {
  closesAt: number;
  idleTimeoutSecs: number;
}

/** An opening on its way, until the daemon answers: the agent asked for, the
 *  Runner it should be on (`null`: this machine, or not known) and the question
 *  it answers first. */
export interface Opening {
  agent: Pick<SupportAgentView, "harness" | "model">;
  runner: string | null;
  question: string;
}

/**
 * The caller's Agent de support, as every surface reads it: whether it lives
 * and where it is (the daemon says, so a reload finds it again), the « Open
 * support agent » window and its question, whether its enlarged terminal is up,
 * « Still there? » while the daemon asks it, and the last answer seen before
 * the terminal was minimized. Opening shows the terminal at once, without
 * waiting for its Runner; asking or resuming shows it too; minimizing hides it
 * and the agent goes on.
 */
interface SupportAgentState {
  status: SupportStatusResponse | null;
  /** The window, the question it opens with and, after an opening that failed,
   *  the agent it was on. */
  dialog: { question: string; choice?: AgentChoice } | null;
  /** The agent being opened, before the daemon answers. */
  opening: Opening | null;
  /** The enlarged terminal of the live agent, or of the one opening, is up. */
  expanded: boolean;
  /** A gesture is on its way. */
  pending: boolean;
  /** « Still there? », while the daemon asks it. */
  stillThere: StillThere | null;
  /** The agent's last output when its terminal was minimized; `null` when
   *  this agent was never minimized here. */
  seenAnswer: string | null;
  /** When its terminal was last minimized (this tab's clock). */
  collapsedAt: number;
  refresh: () => Promise<void>;
  showDialog: (question?: string) => void;
  hideDialog: () => void;
  expand: () => void;
  collapse: () => void;
  /** Open on `choice` (`replace`: close the one open first), `agent` on `runner`
   *  being what is shown meanwhile; `true` when opened. Failed, the window is
   *  back with its question and its agent. */
  open: (choice: AgentChoice, question: string, replace: boolean, shown: Omit<Opening, "question">) => Promise<boolean>;
  /** Ask the live agent, which resumes if it is set aside; `true` when asked. */
  ask: (question: string) => Promise<boolean>;
  /** Resume the agent set aside, without a question. */
  resume: () => Promise<boolean>;
  /** « Keep »: the agent stays, its idle clock starts over. */
  keep: () => Promise<void>;
  end: () => Promise<void>;
  /** Whether `session` is the caller's agent: its Run moved on (`/ws`). */
  isMine: (session: string | undefined) => boolean;
  /** What the daemon said changed of the agent `session` (`/ws`). */
  changed: (session: string, change: SupportChange) => void;
}

/** An answer written this soon after minimizing is the end of what was on
 *  screen, not a new one: the daemon looks at the agents every 5 s, so what it
 *  tells just after a minimize may have been written before. The price: an
 *  answer finished within this delay lights no dot. */
export const SEEN_GRACE_MS = 6_000;

/** What a failed gesture says: the refusal's sentence, else the daemon's message. */
function failure(error: unknown): void {
  toast(refusalSentence(error) ?? (error instanceof Error ? error.message : String(error)), "error");
}

/** Whether the window says this refusal itself: no Runner takes the agent. */
const saidByTheWindow = (error: unknown) =>
  error instanceof ApiError && !!(error.body as { refusal?: unknown } | null | undefined)?.refusal;

/** « Still there? » as the daemon reports it, on this tab's clock. */
function stillThereOf(status: SupportStatusResponse): StillThere | null {
  const asked = status.alive ? status.still_there : null;
  return asked
    ? { closesAt: Date.now() + asked.closes_in_secs * 1000, idleTimeoutSecs: asked.idle_timeout_secs }
    : null;
}

export const useSupportAgent = create<SupportAgentState>((set, get) => {
  // The last thing asked of the daemon: an older read says nothing any more.
  let latest = 0;
  // « End session » while it opens: closed as soon as the daemon opened it.
  let endOnceOpen = false;
  const settle = async (
    gesture: () => Promise<SupportStatusResponse>,
    onFailure: (error: unknown) => void = failure,
  ): Promise<boolean> => {
    // One gesture at a time: a second Enter while one is on its way does nothing.
    if (get().pending) return false;
    set({ pending: true });
    try {
      const status = await gesture();
      latest += 1;
      set({ status, pending: false, stillThere: stillThereOf(status) });
      return true;
    } catch (error) {
      latest += 1;
      set({ pending: false });
      onFailure(error);
      return false;
    }
  };
  return {
    status: null,
    dialog: null,
    opening: null,
    expanded: false,
    pending: false,
    stillThere: null,
    seenAnswer: null,
    collapsedAt: 0,
    refresh: async () => {
      const asked = ++latest;
      try {
        const status = await fetchSupportAgent();
        if (asked !== latest) return;
        set((s) => ({
          status,
          expanded: s.expanded && (status.alive || s.opening !== null),
          stillThere: stillThereOf(status),
          // A reload finds what this browser last saw of this very agent.
          seenAnswer: readSeenAnswer(answerSeenKey(status)),
        }));
      } catch {
        // A daemon that cannot be read keeps what was known.
      }
    },
    showDialog: (question = "") => set({ dialog: { question } }),
    hideDialog: () => set({ dialog: null }),
    expand: () => set((s) => ({ expanded: !!s.status?.alive || s.opening !== null })),
    collapse: () => {
      const { opening } = get();
      // Of one that opens, nothing was read yet, and the one it replaces is over.
      const status = opening ? null : get().status;
      // What it wrote so far is read: only a later answer lights the dot.
      const seen = status?.last_output_at ?? "";
      writeSeenAnswer(status ? answerSeenKey(status) : null, seen);
      // Before its terminal was there, nothing was on screen: no answer is its end.
      const wasOnScreen = status?.phase === "ready";
      set({ expanded: false, seenAnswer: seen, collapsedAt: wasOnScreen ? Date.now() : 0 });
    },
    open: async (choice, question, replace, shown) => {
      if (get().pending) return false;
      endOnceOpen = false;
      set({ dialog: null, opening: { ...shown, question: question.trim() }, expanded: true, stillThere: null });
      const opened = await settle(
        () => openSupportAgent(choice, question, replace),
        (error) => {
          if (!endOnceOpen && !saidByTheWindow(error)) failure(error);
        },
      );
      if (endOnceOpen) {
        // The one it was to replace may be gone as well: read what is left.
        set({ opening: null, expanded: false });
        if (opened) await get().end();
        else void get().refresh();
        return false;
      }
      if (!opened) {
        set({ opening: null, expanded: false, dialog: { question, choice } });
        void get().refresh();
        return false;
      }
      // Minimized while it opened: its first answer lights the dot.
      const { expanded, status } = get();
      if (!expanded && status) writeSeenAnswer(answerSeenKey(status), "");
      set({ opening: null });
      return true;
    },
    ask: async (question) => {
      const asked = await settle(() => askSupportAgent(question));
      if (asked) set({ dialog: null, expanded: true });
      else void get().refresh();
      return asked;
    },
    resume: async () => {
      const resumed = await settle(resumeSupportAgent);
      if (!resumed) void get().refresh();
      return resumed;
    },
    keep: async () => {
      if (!(await settle(keepSupportAgent))) void get().refresh();
    },
    end: async () => {
      if (get().opening) {
        endOnceOpen = true;
        set({ opening: null, expanded: false });
        return;
      }
      if (await settle(closeSupportAgent)) set({ expanded: false });
    },
    isMine: (session) => session !== undefined && get().status?.session === session,
    changed: (session, change) => {
      const status = get().status;
      if (!status) {
        void get().refresh();
        return;
      }
      if (status.session !== session) return;
      switch (change.change) {
        case "opened":
        case "set_aside":
          void get().refresh();
          return;
        case "idle":
          set({
            stillThere: {
              closesAt: Date.now() + change.closes_in_secs * 1000,
              idleTimeoutSecs: change.idle_timeout_secs,
            },
          });
          return;
        case "active":
          set({ stillThere: null });
          return;
        case "answered": {
          const s = get();
          const justMinimized = !s.expanded && Date.now() - s.collapsedAt < SEEN_GRACE_MS;
          if (justMinimized) {
            writeSeenAnswer(answerSeenKey(status), change.last_output_at);
            set({ seenAnswer: change.last_output_at });
          }
          set({ status: { ...status, last_output_at: change.last_output_at } });
          return;
        }
        case "closed":
          // The one that opens replaces it: its view stays.
          set((s) => ({ stillThere: null, expanded: s.expanded && s.opening !== null }));
          if (change.idle) toast("The support agent closed: nobody answered “Still there?”", "info");
          void get().refresh();
          return;
      }
    },
  };
});

/** Where the caller's agent is, one that opens included: `null` when there is none. */
export type SupportWhere = "opening" | "preparing" | "ready" | "set_aside" | "resuming";

export function whereIs({ status, opening }: Pick<SupportAgentState, "status" | "opening">): SupportWhere | null {
  if (opening) return "opening";
  if (!status?.alive) return null;
  if (status.phase === "set_aside") return status.set_aside?.resuming ? "resuming" : "set_aside";
  return status.phase ?? "ready";
}

/** Whether the agent answered since its terminal was minimized here. */
export function useSupportAgentUnread(): boolean {
  return useSupportAgent((s) => !s.expanded && hasNewAnswer(s.status, s.seenAnswer));
}
