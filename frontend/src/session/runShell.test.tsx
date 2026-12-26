import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { installAgrandirShortcut } from "../shared/lib/agrandirShortcut";
import { foreground } from "../shared/lib/foreground";
import { clickBackdrop } from "../test/clickBackdrop";
import { fakeDaemon, settle, Status, type FakeDaemon } from "../test/daemon";
import { seen } from "../test/seen";
import { layTerminalsOut } from "../test/terminals";
import RunShellModal from "./components/RunShellModal";
import { useRunShell } from "./store/useRunShell";

let daemon: FakeDaemon;
beforeEach(() => {
  daemon = fakeDaemon({
    "POST /sessions/r%2F1/shell": { session: "pdo-shell-r/1", created: true },
    "GET /sessions/*/terminal-zoom": { zoom: 100, hosted: false },
  });
  layTerminalsOut();
});
afterEach(() => {
  cleanup();
  expect(daemon.unknown).toEqual([]);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A finished Run's button, and the shell it opens. */
function Run({ name }: { name: string | null }) {
  const { shell, open, close } = useRunShell();
  return (
    <>
      <button onClick={() => void open("r/1", name)}>Open shell</button>
      {shell && <RunShellModal session={shell.session} runName={shell.runName} onClose={close} />}
    </>
  );
}
async function openShell(name: string | null) {
  cleanup();
  render(<Run name={name} />);
  fireEvent.click(screen.getByRole("button", { name: "Open shell" }));
  await settle(20);
  await settle(20);
}
function look() {
  const copy = document.body.cloneNode(true) as HTMLElement;
  for (const cells of copy.querySelectorAll(".xterm")) cells.remove();
  return seen(copy);
}
const CLOSED = ["[Open shell]"];
const BAR = (title: string) =>
  `<keyboard> ${title} [<terminal> tmux session: pdo-shell-r/1 (click to copy, for tmux attach -t)] connected ` +
  "[off <copy> Copy selection] [<external-link> Detach to OS terminal]";

it("a finished Run's shell says whose worktree it is in; none when the worktree is gone", async () => {
  await openShell("  Fix login ");
  expect(look()).toEqual([...CLOSED, "Run shell Fix login", "[<x> Close shell]", BAR("Fix login › Shell")]);
  expect(daemon.asked(/^POST/)).toEqual(["POST /sessions/r/1/shell"]);
  await openShell("r/1"); // the id standing for a name is none
  expect(look()).toEqual([...CLOSED, "Run shell", "[<x> Close shell]", BAR("Shell")]);
  daemon.on("POST /sessions/r%2F1/shell", new Status(409, { error: "worktree_gone" }));
  await openShell("Fix login");
  expect(look()).toEqual(CLOSED);
});

it("closes on X, on its backdrop and on Escape out of the terminal: the shell lives on", async () => {
  // Under it, a node's terminal the Agrandir shortcut must not reach.
  const under = vi.fn();
  const undo = [foreground.register({ kind: "target", layer: "terminal", toggle: under }), installAgrandirShortcut()];
  const agrandir = () => fireEvent.keyDown(document.body, { key: "Enter", ctrlKey: true, shiftKey: true });
  const modal = () => screen.queryByTestId("run-shell-modal")!;
  const terminal = () => modal().querySelector<HTMLElement>(".xterm-helper-textarea")!;
  const after = async (gesture: () => void) => {
    gesture();
    await settle(20);
    return modal() ? "open" : `detached with ${daemon.socket("/sessions/pdo-shell-r%2F1/pty").closedWith}`;
  };
  await openShell(null);
  expect({
    "a click inside": await after(() => clickBackdrop(modal().firstElementChild!)),
    "a selection released on the backdrop": await after(() => {
      fireEvent.pointerDown(terminal());
      fireEvent.pointerUp(modal());
      fireEvent.click(modal());
    }),
    "another key": await after(() => fireEvent.keyDown(document.body, { key: "a" })),
    "the Agrandir shortcut": await after(agrandir),
    "Escape of vim": await after(() => {
      act(() => terminal().focus());
      fireEvent.keyDown(terminal(), { key: "Escape" });
    }),
    Escape: await after(() => {
      act(() => terminal().blur());
      fireEvent.keyDown(document.body, { key: "Escape" });
    }),
  }).toEqual({
    "a click inside": "open",
    "a selection released on the backdrop": "open",
    "another key": "open",
    "the Agrandir shortcut": "open",
    "Escape of vim": "open",
    Escape: "detached with 1000",
  });
  expect(under).not.toHaveBeenCalled();
  agrandir();
  expect(under).toHaveBeenCalledTimes(1);
  undo.forEach((u) => u());
  await openShell(null);
  expect(await after(() => fireEvent.click(screen.getByRole("button", { name: "Close shell" })))).toBe("detached with 1000");
  // Closed, it no longer listens to Escape.
  const close = vi.fn();
  const alone = render(<RunShellModal session="pdo-shell-r/1" runName="  " onClose={close} />);
  await settle(20);
  expect([look().slice(-3)[0], screen.queryByTestId("run-shell-run-name")]).toEqual(["Run shell", null]);
  alone.unmount();
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(close).not.toHaveBeenCalled();
  await openShell(null);
  expect(await after(() => clickBackdrop(modal()))).toBe("detached with 1000");
  expect(daemon.asked(/^(DELETE|PUT)/)).toEqual([]);
});
