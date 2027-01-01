import { useEffect, useLayoutEffect, useRef } from "react";
import { Box, Laptop, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { terminalTitle } from "../model/terminalIdentity";
import { armTerminalFocus, resetTerminalFocusIntent } from "../model/terminalFocusIntent";
import type { ShellResponse } from "../../shared/generated/ShellResponse";
import { Chip } from "../../shared/ui/kit";
import { useBackdropDismiss } from "../../shared/ui/kit/backdropDismiss";
import { giveFocusBack } from "../../shared/ui/kit/focusGivenBack";
import { keepTabInside } from "../../shared/ui/kit/focusTrap";
import { useModalScreen } from "../../shared/lib/useForegroundSurface";
import { lazyView } from "../../shared/lib/lazyView";

const TmuxTerminal = lazyView(() => import("./TmuxTerminal"));

interface Props {
  /** tmux session to attach to (e.g. `pdo-shell-<run-id>`), from `openRunShell`. */
  session: string;
  /** The Run's name, so the shell says whose worktree it is in; `null`: none. */
  runName?: string | null;
  /** Where the shell runs (ACD-717): said in the title. */
  place: ShellResponse["place"];
  onClose: () => void;
}

/**
 * Ad-hoc bash shell in a terminal run's pipeline worktree (#316 / ADR-0021).
 *
 * A thin frame around the existing inline `TmuxTerminal`: the daemon has already
 * created (or re-attached) the `pdo-shell-<run-id>` session, and the terminal's
 * PTY WebSocket (`WS /sessions/<session>/pty`) opens itself from the session
 * name — no attach API to call here. The shell session is *persistent*: closing
 * this modal detaches (tmux keeps it alive), so a re-open re-attaches the same
 * scrollback.
 */
export default function RunShellModal({ session, runName, place, onClose }: Props) {
  const { t } = useTranslation("session");
  // A modal made by hand: it hides what is under it from the Agrandir shortcut.
  useModalScreen();
  const frame = useRef<HTMLDivElement>(null);
  // The keyboard comes in at the opening, however the shell was opened: to the
  // frame, then to the terminal once it opens (its code may still be loading),
  // unless the user moved the focus meanwhile. Closing gives it back to the
  // control it was on: the toolbar button, or the « ⋯ » of a row, whose menu
  // gave it the focus back first. A layout effect: it runs before the
  // terminal's own effect, which consumes the intent.
  useLayoutEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    frame.current?.focus({ preventScroll: true });
    armTerminalFocus(frame.current);
    return () => {
      resetTerminalFocusIntent();
      giveFocusBack(opener);
    };
  }, []);
  // Escape-to-close, but not at the terminal's expense. Unlike a plain
  // confirm/markdown modal, this one wraps a live shell where Escape is a
  // load-bearing key (vim, less, readline all consume it). So:
  //   - listen in the CAPTURE phase, so we always see Escape *before* xterm can
  //     stopPropagation it (iteration 1's bubble-phase listener silently lost
  //     Escape whenever the terminal had focus — the non-blocking validation
  //     finding);
  //   - but bail when the xterm textarea is the active element, letting Escape
  //     flow to the shell so interactive tools keep working.
  // Focus anywhere else (the Close button, the backdrop, nothing) closes the
  // modal; the X button and backdrop click are the always-on close affordances.
  // Tab follows the same rule: the shell's completion in the terminal, kept
  // inside the window anywhere else.
  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      if (e.key !== "Escape" && e.key !== "Tab") return;
      const active = document.activeElement;
      if (active && active.classList.contains("xterm-helper-textarea")) return;
      if (e.key === "Escape") onClose();
      else if (frame.current) keepTabInside(e, frame.current);
    }
    document.addEventListener("keydown", handleKey, true);
    return () => document.removeEventListener("keydown", handleKey, true);
  }, [onClose]);
  const backdrop = useBackdropDismiss(onClose);

  return (
    <div
      className="fixed inset-0 z-50 grid place-items-center"
      style={{ background: "rgba(5,7,10,0.66)", backdropFilter: "blur(4px)" }}
      {...backdrop}
      data-testid="run-shell-modal"
    >
      <div
        ref={frame}
        tabIndex={-1}
        className="flex h-[calc(80vh/var(--app-zoom,1))] w-[860px] max-w-[calc(92vw/var(--app-zoom,1))] flex-col overflow-hidden rounded-lg border border-line-strong bg-surface-1 outline-none"
        style={{ boxShadow: "0 30px 80px rgba(0,0,0,0.6)" }}
        role="dialog"
        aria-modal="true"
        aria-label="Run shell"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-line px-4 py-3">
          <div className="flex min-w-0 items-center gap-2">
            <span className="shrink-0 font-medium text-text text-md">
              Run shell
            </span>
            {runName?.trim() && (
              <span className="truncate text-text-2 text-sm" data-testid="run-shell-run-name">
                {runName.trim()}
              </span>
            )}
            <span className="flex shrink-0" data-testid="run-shell-place">
              <Chip icon={place === "container" ? Box : Laptop}>{t(`runShell.place.${place}`)}</Chip>
            </span>
          </div>
          <button
            onClick={onClose}
            className="rounded p-1 text-text-3 hover:bg-hover hover:text-text"
            aria-label="Close shell"
            data-testid="run-shell-close"
          >
            <X size={14} />
          </button>
        </div>

        {/* Body — the inline terminal fills the remaining height. */}
        <div className="flex min-h-0 flex-1 flex-col">
          <TmuxTerminal session={session} title={terminalTitle(runName, "Shell")} expanded />
        </div>
      </div>
    </div>
  );
}
