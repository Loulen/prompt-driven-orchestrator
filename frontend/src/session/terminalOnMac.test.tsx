import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { fakeDaemon, settle } from "../test/daemon";
import { hands, layTerminalsOut } from "../test/terminals";
import TmuxTerminal from "./components/TmuxTerminal";

// xterm reads the platform once, when it loads, and not at all when it sees Node's `process.title`:
// a file of its own.
const title = vi.hoisted(() => {
  Object.defineProperty(navigator, "platform", { value: "MacIntel" });
  const found = Object.getOwnPropertyDescriptor(process, "title")!;
  Reflect.deleteProperty(process, "title");
  return found;
});
Object.defineProperty(process, "title", title);

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("on a Mac a plain drag selects under tmux's mouse mode, Cmd+C copies and Ctrl+C interrupts (#772, #1046)", async () => {
  const copied: string[] = [];
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text: string) => void copied.push(text) }, configurable: true });
  const daemon = fakeDaemon();
  const terms = layTerminalsOut();
  render(<TmuxTerminal session="s1" />);
  await settle(20);
  const pty = daemon.socket("/sessions/s1/pty");
  pty.print("  sudo systemctl restart docker\x1b[?1003h\x1b[?1006h");
  await settle(20);
  pty.received.length = 0;

  hands.drag(terms.last, [2, 0], [16, 0]);
  await settle(20);
  hands.hover(terms.last, [20, 1]);
  expect([terms.last.getSelection(), pty.received]).toEqual(["sudo systemctl", []]);
  hands.press(terms.last, "c", { ctrlKey: true });
  expect([copied, pty.received.splice(0)]).toEqual([[], ['"\\u0003"']]);

  hands.drag(terms.last, [2, 0], [15, 0]);
  hands.press(terms.last, "c", { metaKey: true });
  expect([copied, pty.received, terms.last.hasSelection()]).toEqual([["sudo systemct"], [], false]);
});
