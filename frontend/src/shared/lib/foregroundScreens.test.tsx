// CORE-425, CORE-544: the surfaces over the app hide the node's terminal from
// the Agrandir shortcut (a framed modal is its target instead, a modal without
// a frame a screen), and the chord submits none of them.
import { fireEvent, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { installAgrandirShortcut } from "./agrandirShortcut";
import { BehindContext } from "./behindLayer";
import { foreground, isOnScreen, resolveForeground } from "./foreground";
import { Modal, ConfirmDialog } from "../ui/kit/Modal";
import OverlayDialog from "../ui/OverlayDialog";
import FullWindowShell from "../ui/FullWindowShell";
import WelcomeModal from "../../app/tour/WelcomeModal";
import UpdateWaitingOverlay from "../../platform/components/UpdateWaitingOverlay";
import { IDLE } from "../../platform/model/updateFlow";

const AGRANDIR = { key: "Enter", ctrlKey: true, shiftKey: true };

describe("the surfaces that hide the node's terminal", () => {
  let terminal = vi.fn();
  let cleanup = () => {};
  beforeEach(() => {
    terminal = vi.fn();
    const off = foreground.register({ kind: "target", layer: "terminal", toggle: terminal });
    const uninstall = installAgrandirShortcut();
    cleanup = () => {
      uninstall();
      off();
    };
  });
  afterEach(() => cleanup());

  const cases: [string, () => ReactElement][] = [
    ["a kit Modal", () => <Modal title="New environment" onClose={() => {}}>body</Modal>],
    ["a kit Modal without gestures", () => <Modal title="Token" gestures={false} onClose={() => {}}>body</Modal>],
    ["a confirmation", () => <ConfirmDialog title="Archive?" actionLabel="Archive" onConfirm={() => {}} onClose={() => {}} />],
    ["an OverlayDialog", () => <OverlayDialog title="New Run" onClose={() => {}}>body</OverlayDialog>],
    // CORE-544: the modals made by hand, without a cadre de modale, are screens.
    ["the welcome modal", () => <WelcomeModal onStartFullTour={() => {}} onStartTour={() => {}} onLater={() => {}} />],
    [
      "the update's waiting screen",
      () => (
        <UpdateWaitingOverlay
          flow={{ ...IDLE, attemptId: "a1", fromVersion: "1.0.0", startedAt: Date.now(), phase: "applying" }}
          onDismiss={() => {}}
          onOpenVersionSettings={() => {}}
        />
      ),
    ],
    [
      "a full-window surface (Settings, Stats, an extension's page)",
      () => (
        <FullWindowShell title="Settings" testId="settings" onClose={() => {}} closeLabel="Close settings">
          main
        </FullWindowShell>
      ),
    ],
  ];

  it.each(cases)("%s leaves the terminal under it alone", (_name, ui) => {
    render(ui());
    fireEvent.keyDown(document.body, AGRANDIR);
    expect(terminal).not.toHaveBeenCalled();
  });

  it("the idle update screen, always mounted, hides nothing", () => {
    render(<UpdateWaitingOverlay flow={IDLE} onDismiss={() => {}} onOpenVersionSettings={() => {}} />);
    fireEvent.keyDown(document.body, AGRANDIR);
    expect(terminal).toHaveBeenCalledTimes(1);
  });

  it("the shortcut no longer submits a Modal or an OverlayDialog (Ctrl+Enter still does)", () => {
    const submitModal = vi.fn();
    const submitOverlay = vi.fn();
    render(
      <>
        <Modal title="Modal" onClose={() => {}} onSubmit={submitModal}>
          <input aria-label="in modal" />
        </Modal>
        <OverlayDialog title="Overlay" onClose={() => {}} onSubmit={submitOverlay}>
          <input aria-label="in overlay" />
        </OverlayDialog>
      </>,
    );
    fireEvent.keyDown(screen.getByLabelText("in modal"), AGRANDIR);
    fireEvent.keyDown(screen.getByLabelText("in overlay"), AGRANDIR);
    expect(submitModal).not.toHaveBeenCalled();
    expect(submitOverlay).not.toHaveBeenCalled();
    fireEvent.keyDown(screen.getByLabelText("in modal"), { key: "Enter", ctrlKey: true });
    fireEvent.keyDown(screen.getByLabelText("in overlay"), { key: "Enter", ctrlKey: true });
    expect(submitModal).toHaveBeenCalledTimes(1);
    expect(submitOverlay).toHaveBeenCalledTimes(1);
  });
});

describe("a surface off screen", () => {
  it("neither aims nor hides", () => {
    const shown = vi.fn();
    const hidden = vi.fn();
    const visible = { kind: "target" as const, layer: "terminal" as const, toggle: shown };
    expect(
      resolveForeground([
        visible,
        { kind: "target", layer: "terminal", toggle: hidden, shown: () => false },
        { kind: "screen", layer: "modal", shown: () => false },
      ]),
    ).toBe(visible);
  });

  it("is told by a hidden or inert ancestor, or a detached element", () => {
    const pane = document.createElement("div");
    const el = document.createElement("div");
    pane.appendChild(el);
    document.body.appendChild(pane);
    expect(isOnScreen(el)).toBe(true);
    pane.hidden = true;
    expect(isOnScreen(el)).toBe(false);
    pane.hidden = false;
    pane.setAttribute("inert", "");
    expect(isOnScreen(el)).toBe(false);
    pane.remove();
    expect(isOnScreen(el)).toBe(false);
    expect(isOnScreen(null)).toBe(false);
  });
});

describe("a full-window surface behind New Run", () => {
  it("does not hide New Run from the shortcut, whichever mounted last", () => {
    const newRun = vi.fn();
    const off = foreground.register({ kind: "target", layer: "modal", toggle: newRun });
    const ui = (behind: boolean) => (
      <BehindContext value={behind}>
        <FullWindowShell title="Settings" testId="settings" onClose={() => {}} closeLabel="Close settings">
          main
        </FullWindowShell>
      </BehindContext>
    );
    const { rerender } = render(ui(true));
    foreground.resolve()?.toggle();
    expect(newRun).toHaveBeenCalledTimes(1);
    rerender(ui(false));
    expect(foreground.resolve()).toBeNull();
    off();
  });
});
