import { fireEvent, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import WelcomeModal from "../../app/tour/WelcomeModal";
import { installReadOnlyGuard } from "../../lib/tourReadOnly";
import UpdateWaitingOverlay from "../../platform/components/UpdateWaitingOverlay";
import { IDLE } from "../../platform/model/updateFlow";
import { table } from "../../test/table";
import FullWindowShell from "../ui/FullWindowShell";
import { ConfirmDialog, Modal } from "../ui/kit/Modal";
import OverlayDialog from "../ui/OverlayDialog";
import { useAgrandirShortcut } from "./agrandirShortcut";
import { createForegroundRegistry, foreground, isOnScreen, resolveForeground, type Surface, type TargetSurface } from "./foreground";

const CHORD = { key: "Enter", ctrlKey: true, shiftKey: true };
const nothing = () => {};

it("aims at the highest surface on screen, and at nothing under a screen", () => {
  const outer = document.createElement("div");
  const inner = outer.appendChild(document.createElement("div"));
  const surface = (name: string, layer: Surface["layer"], more: Partial<TargetSurface> = {}): Surface => ({ kind: "target", layer, toggle: vi.fn().mockName(name), ...more });
  const [terminal, modal, second, large] = [surface("terminal", "terminal"), surface("modal", "modal"), surface("second", "modal"), surface("large", "lightbox")];
  const cover: Surface = { kind: "screen", layer: "modal" };
  const [inside, around] = [surface("inside", "modal", { node: () => inner }), surface("around", "modal", { node: () => outer })];
  const diagram = surface("diagram", "lightbox") as TargetSurface;
  table<Surface[], string | null>({
    "nothing there": [[], null],
    "the highest layer": [[terminal, modal], "modal"],
    "the highest layer, opened first": [[large, modal, terminal], "large"],
    "the last one of a layer": [[modal, second], "second"],
    "the one inside the other": [[around, inside], "inside"],
    "the one inside the other, drawn first": [[inside, around], "inside"],
    "a screen on top": [[terminal, cover], null],
    "a screen under": [[cover, modal], "modal"],
    "a screen inside a modal": [[{ ...cover, node: () => inner }, around], null],
    "the diagram a modal holds": [[surface("artifact", "modal", { preferred: () => diagram })], "diagram"],
    "a modal with no diagram on screen": [[surface("artifact", "modal", { preferred: () => null })], "artifact"],
    "under a hidden pane": [[terminal, surface("hidden", "modal", { shown: () => false }), { ...cover, shown: () => false }], "terminal"],
  }, (stack) => vi.mocked(resolveForeground(stack)?.toggle)?.getMockName() ?? null);

  // Registered twice, a surface leaves twice.
  const registry = createForegroundRegistry();
  const leave = registry.register(terminal);
  const leaveAgain = registry.register(terminal);
  leave();
  leave();
  expect(registry.resolve()).toBe(terminal);
  leaveAgain();
  expect(registry.resolve()).toBeNull();
});

it("tells what is on screen by the panes around it", () => {
  const pane = document.body.appendChild(document.createElement("div"));
  const el = pane.appendChild(document.createElement("div"));
  const seen = [isOnScreen(el)];
  for (const how of ["hidden", "inert"]) {
    pane.setAttribute(how, "");
    seen.push(isOnScreen(el));
    pane.removeAttribute(how);
  }
  pane.remove();
  expect([...seen, isOnScreen(el), isOnScreen(null)]).toEqual([true, false, false, false, false]);
});

describe("the Agrandir chord", () => {
  let enlarged: ReturnType<typeof vi.fn<() => void>>;
  let leave: () => void;
  const App = () => (useAgrandirShortcut(), (<textarea aria-label="prompt" />));
  beforeEach(() => {
    enlarged = vi.fn();
    leave = foreground.register({ kind: "target", layer: "terminal", toggle: enlarged });
    render(<App />);
  });
  afterEach(() => leave());

  it("enlarges the terminal once, and nobody else hears it", () => {
    const heard = vi.fn();
    const field = screen.getByLabelText("prompt");
    field.addEventListener("keydown", heard);
    /** Whether the browser is left the key, how often the terminal was toggled, how often the field heard. */
    const press = (init: object) => [fireEvent.keyDown(field, init), enlarged.mock.calls.length, heard.mock.calls.length];
    expect([press(CHORD), press({ ...CHORD, repeat: true }), press({ ...CHORD, shiftKey: false })]).toEqual([[false, 1, 0], [false, 1, 0], [true, 1, 1]]);

    const unlock = installReadOnlyGuard(() => ({ regions: [field], open: [], explore: [] })); // the tour's
    press(CHORD);
    expect(enlarged).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document.body, CHORD);
    expect(enlarged).toHaveBeenCalledTimes(2);
    unlock();

    leave();
    expect(press(CHORD)).toEqual([true, 2, 2]);
  });

  const opened = { ...IDLE, attemptId: "a1", fromVersion: "1.0.0", startedAt: Date.now(), phase: "applying" as const };
  it.each<[string, ReactElement, number]>([
    ["a modal", <Modal title="New environment" onClose={nothing}>body</Modal>, 0],
    ["a modal that cannot enlarge", <Modal title="Token" gestures={false} onClose={nothing}>body</Modal>, 0],
    ["a confirmation", <ConfirmDialog title="Archive?" actionLabel="Archive" onConfirm={nothing} onClose={nothing} />, 0],
    ["an overlay dialog", <OverlayDialog title="New Run" onClose={nothing}>body</OverlayDialog>, 0],
    ["the welcome modal", <WelcomeModal onStartFullTour={nothing} onStartTour={nothing} onLater={nothing} />, 0],
    ["the update's waiting screen", <UpdateWaitingOverlay flow={opened} onDismiss={nothing} onOpenVersionSettings={nothing} />, 0],
    ["Settings, over the whole window", <FullWindowShell title="Settings" testId="settings" onClose={nothing} closeLabel="Close">main</FullWindowShell>, 0],
    ["the update's screen while nothing is updated", <UpdateWaitingOverlay flow={IDLE} onDismiss={nothing} onOpenVersionSettings={nothing} />, 1],
  ])("under %s, the terminal is left alone, until it closes", (_, over, toggled) => {
    const { unmount } = render(over);
    fireEvent.keyDown(document.body, CHORD);
    expect(enlarged).toHaveBeenCalledTimes(toggled);
    unmount();
    fireEvent.keyDown(document.body, CHORD);
    expect(enlarged).toHaveBeenCalledTimes(toggled + 1);
  });

  it("does not submit the modal it is pressed in, as Ctrl+Enter does", () => {
    const submitted = vi.fn();
    render(
      <>
        <Modal title="Modal" onClose={nothing} onSubmit={() => submitted("modal")}><input aria-label="in modal" /></Modal>
        <OverlayDialog title="Overlay" onClose={nothing} onSubmit={() => submitted("overlay")}><input aria-label="in overlay" /></OverlayDialog>
      </>,
    );
    for (const name of ["in modal", "in overlay"]) fireEvent.keyDown(screen.getByLabelText(name), CHORD);
    expect(submitted).not.toHaveBeenCalled();
    for (const name of ["in modal", "in overlay"]) fireEvent.keyDown(screen.getByLabelText(name), { key: "Enter", ctrlKey: true });
    expect(submitted.mock.calls).toEqual([["modal"], ["overlay"]]);
  });
});
