import { render, screen, fireEvent, waitFor, act, within } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach, onTestFinished } from "vitest";
import { DEFAULT_UI_SCALE, setUiScale } from "../../lib/uiScale";
import { armTerminalFocus, resetTerminalFocusIntent } from "../model/terminalFocusIntent";
import { setTheme } from "../../hooks/useTheme";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const wsInstances: MockWebSocket[] = [];

class MockWebSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static CLOSING = 2;
  static CLOSED = 3;
  CONNECTING = 0;
  OPEN = 1;
  CLOSING = 2;
  CLOSED = 3;

  url: string;
  readyState = MockWebSocket.OPEN;
  binaryType = "blob";
  sent: unknown[] = [];
  listeners: Record<string, ((...args: unknown[]) => void)[]> = {};

  constructor(url: string) {
    this.url = url;
    wsInstances.push(this);
    setTimeout(() => this.fireEvent("open", {}), 0);
  }

  addEventListener(type: string, fn: (...args: unknown[]) => void) {
    if (!this.listeners[type]) this.listeners[type] = [];
    this.listeners[type].push(fn);
  }

  removeEventListener() {}

  fireEvent(type: string, event: unknown) {
    for (const fn of this.listeners[type] ?? []) {
      fn(event);
    }
  }

  send(data: unknown) {
    this.sent.push(data);
  }

  close() {
    this.readyState = MockWebSocket.CLOSED;
    this.fireEvent("close", {});
  }
}

vi.stubGlobal("WebSocket", MockWebSocket);

// ADR-0083: the terminal opens its PTY through the probe. The probe has its
// own tests (`probedSocket.test.ts`); here it always succeeds at once, so the
// socket exists as soon as the terminal mounts, as these tests read it.
const { probedOpens, probedStates } = vi.hoisted(() => ({
  probedOpens: [] as { path: string; options: unknown }[],
  // Each probed socket's state, set by the test as the probe would (a drop,
  // a silence, offline: `hors_ligne`; reopened: `ouvert`).
  probedStates: [] as ((state: string) => void)[],
}));
vi.mock("../../shared/http/probedSocket", () => ({
  openProbedSocket(path: string, options: unknown) {
    probedOpens.push({ path, options });
    const ws = new MockWebSocket(`ws://localhost${path}`);
    ws.binaryType = "arraybuffer";
    let state = "connexion";
    const stateListeners: ((s: string) => void)[] = [];
    const setState = (next: string) => {
      state = next;
      stateListeners.forEach((l) => l(next));
    };
    ws.addEventListener("open", () => setState("ouvert"));
    ws.addEventListener("close", () => setState("hors_ligne"));
    probedStates.push(setState);
    return {
      get state() {
        return state;
      },
      send(data: unknown) {
        if (ws.readyState !== MockWebSocket.OPEN) return false;
        ws.send(data);
        return true;
      },
      onMessage(listener: (data: unknown) => void) {
        ws.addEventListener("message", (e) => listener((e as { data: unknown }).data));
        return () => {};
      },
      onState(listener: (s: string) => void) {
        stateListeners.push(listener);
        return () => {};
      },
      close() {
        ws.close();
      },
    };
  },
}));

// Use vi.hoisted to create mocks that are accessible in vi.mock factories
const { mockTerminalCalls, mockTerminalInstances, proposeDimensionsImpl } = vi.hoisted(() => {
  const calls: unknown[][] = [];
  const instances: MockTerminal[] = [];
  // Mutable holder so tests can override what FitAddon.proposeDimensions returns.
  const impl: { current: () => { cols: number; rows: number } | undefined } = {
    current: () => ({ cols: 80, rows: 24 }),
  };
  return {
    mockTerminalCalls: calls,
    mockTerminalInstances: instances,
    proposeDimensionsImpl: impl,
  };
});

interface MockTerminal {
  loadAddon: ReturnType<typeof vi.fn>;
  focus: ReturnType<typeof vi.fn>;
  open: ReturnType<typeof vi.fn>;
  write: ReturnType<typeof vi.fn>;
  onData: ReturnType<typeof vi.fn>;
  onBinary: ReturnType<typeof vi.fn>;
  dispose: ReturnType<typeof vi.fn>;
  scrollLines: ReturnType<typeof vi.fn>;
  attachCustomKeyEventHandler: ReturnType<typeof vi.fn>;
  onSelectionChange: ReturnType<typeof vi.fn>;
  hasSelection: ReturnType<typeof vi.fn>;
  getSelection: ReturnType<typeof vi.fn>;
  getSelectionPosition: ReturnType<typeof vi.fn>;
  clearSelection: ReturnType<typeof vi.fn>;
  /** What the component registered via attachCustomKeyEventHandler. */
  keyHandler: ((ev: KeyboardEvent) => boolean) | null;
  /** Fire the onSelectionChange subscribers. */
  emitSelectionChange: () => void;
  buffer: {
    active: { baseY: number; viewportY: number; type: "normal" | "alternate" };
    normal: { baseY: number };
  };
  modes: {
    mouseTrackingMode: "none" | "x10" | "vt200" | "drag" | "any";
  };
  rows: number;
  cols: number;
  options: { fontSize: number; theme?: unknown };
  resize: ReturnType<typeof vi.fn>;
  /** #876: the typography xterm would measure with, captured inside `open()`. */
  typographyAtOpen: { letterSpacing: string; fontFeatureSettings: string } | null;
}

vi.mock("@xterm/xterm", () => ({
  Terminal: function Terminal(config: unknown) {
    mockTerminalCalls.push([config]);
    const selectionListeners: (() => void)[] = [];
    const instance: MockTerminal = {
      loadAddon: vi.fn(),
      focus: vi.fn(),
      open: vi.fn((el: HTMLElement) => {
        const cs = getComputedStyle(el);
        instance.typographyAtOpen = {
          letterSpacing: cs.letterSpacing,
          fontFeatureSettings: cs.fontFeatureSettings,
        };
      }),
      write: vi.fn(),
      onData: vi.fn(() => ({ dispose: vi.fn() })),
      onBinary: vi.fn(() => ({ dispose: vi.fn() })),
      dispose: vi.fn(),
      scrollLines: vi.fn(),
      attachCustomKeyEventHandler: vi.fn((fn: (ev: KeyboardEvent) => boolean) => {
        instance.keyHandler = fn;
      }),
      onSelectionChange: vi.fn((fn: () => void) => {
        selectionListeners.push(fn);
        return { dispose: vi.fn() };
      }),
      hasSelection: vi.fn(() => false),
      getSelection: vi.fn(() => ""),
      getSelectionPosition: vi.fn((): unknown => undefined),
      clearSelection: vi.fn(),
      keyHandler: null,
      emitSelectionChange: () => selectionListeners.forEach((fn) => fn()),
      buffer: {
        active: { baseY: 50, viewportY: 25, type: "normal" },
        normal: { baseY: 50 },
      },
      modes: {
        mouseTrackingMode: "none",
      },
      rows: 24,
      cols: 80,
      options: { fontSize: (config as { fontSize: number }).fontSize },
      resize: vi.fn(),
      typographyAtOpen: null,
    };
    mockTerminalInstances.push(instance);
    return instance;
  },
}));

vi.mock("@xterm/addon-fit", () => ({
  FitAddon: function FitAddon() {
    return {
      fit: vi.fn(),
      proposeDimensions: vi.fn(() => proposeDimensionsImpl.current()),
    };
  },
}));

vi.mock("@xterm/addon-web-links", () => ({
  WebLinksAddon: function WebLinksAddon() {},
}));

vi.mock("@xterm/xterm/css/xterm.css", () => ({}));

const fetchPaneMock = vi.fn();
// A refused PTY upgrade asks the access route why (a drop before opening, in the tests above).
const fetchPtyAccessMock = vi.fn<(session: string) => Promise<unknown>>(async () => ({ access: "drives" }));

vi.mock("../api/sessions", () => ({
  attachSession: vi.fn(),
  fetchPane: (...args: unknown[]) => fetchPaneMock(...args),
  fetchPtyAccess: (session: string) => fetchPtyAccessMock(session),
  // CORE-124: the Zoom du terminal the exported terminal reads.
  fetchTerminalZoom: async (session: string) =>
    session.startsWith("pdo-hosted-") ? { zoom: 150, hosted: true } : { zoom: 100, hosted: false },
  putTerminalZoom: vi.fn(),
}));

// CORE-744: it asks whether the session is up before it connects.
vi.mock("../api/hostedSessions", () => ({
  fetchHostedSession: async (id: string) => ({ id, state: "running" }),
}));

// The exported terminal follows its zoom on the tab's stream; not opened here.
vi.mock("../../run/store/useDaemonSocket", () => ({
  subscribe: () => () => {},
  useDaemonSocket: () => ({ status: "connected", subscribe: stableSubscribe }),
}));
const stableSubscribe = () => () => {};

// Exposes the tooltip text on a wrapper, unless the tooltip is disabled.
vi.mock("../../shared/ui/tooltip", () => ({
  Tooltip: ({
    children,
    content,
    disabled,
  }: {
    children: React.ReactNode;
    content: string;
    disabled?: boolean;
  }) => <span data-tooltip={disabled ? undefined : content}>{children}</span>,
}));

import TmuxTerminal from "./TmuxTerminal";
import { requestTakeControl } from "../model/terminalRole";
import SessionTerminal from "./SessionTerminal";
import { attachSession } from "../api/sessions";
import { ApiError } from "../../shared/http/client";
import { resetToasts, useToasts } from "../../shared/ui/toast";

/** CORE-280: a `paste` event as the browser fires it, its clipboard holding `files` and `text`. */
function paste(target: Element, files: File[], text = "") {
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", { value: { files, getData: () => text } });
  act(() => {
    target.dispatchEvent(event);
  });
  return event;
}
const png = () => new File([new Uint8Array([137, 80, 78, 71])], "image.png", { type: "image/png" });

describe("TmuxTerminal", () => {
  beforeEach(() => {
    wsInstances.length = 0;
    mockTerminalCalls.length = 0;
    mockTerminalInstances.length = 0;
    proposeDimensionsImpl.current = () => ({ cols: 80, rows: 24 });
    fetchPaneMock.mockReset();
  });

  afterEach(() => {
    wsInstances.forEach((ws) => ws.close());
  });

  it("CORE-494: takes the keyboard when a mouse click armed the focus, once", () => {
    resetTerminalFocusIntent();
    armTerminalFocus(null);
    const { unmount } = render(<TmuxTerminal session="pdo-mgr-run1" />);
    expect(mockTerminalInstances[0].focus).toHaveBeenCalledTimes(1);
    unmount();
    render(<TmuxTerminal session="pdo-mgr-run1" />);
    expect(mockTerminalInstances[1].focus).not.toHaveBeenCalled();
  });

  it("renders terminal container and toolbar", () => {
    render(<TmuxTerminal session="pdo-run1-node1-iter-1" />);
    expect(screen.getByTestId("tmux-terminal")).toBeInTheDocument();
    expect(screen.getByTestId("term-toolbar")).toBeInTheDocument();
    expect(screen.getByTestId("xterm-container")).toBeInTheDocument();
  });

  // #876: xterm's DOM renderer derives `.xterm-rows { letter-spacing }` from a
  // DOM measure of "W" that inherits the page's `letter-spacing` (body sets
  // -0.005em). That makes every row wider than the grid tmux was sized to, and
  // the last columns get clipped. jsdom has no layout to see the overflow, so
  // the guard is the reset itself, which must already hold when xterm opens
  // and measures.
  it("neutralises inherited typography on the container before xterm opens (#876)", () => {
    document.body.style.letterSpacing = "-0.005em";
    document.body.style.fontFeatureSettings = '"ss01", "cv11"';
    try {
      render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);

      const term = mockTerminalInstances[0];
      expect(term.open).toHaveBeenCalledWith(screen.getByTestId("xterm-container"));
      expect(term.typographyAtOpen).toEqual({
        letterSpacing: "normal",
        fontFeatureSettings: "normal",
      });
    } finally {
      document.body.style.letterSpacing = "";
      document.body.style.fontFeatureSettings = "";
    }
  });

  it("connects WebSocket to /sessions/<id>/pty", () => {
    probedOpens.length = 0;
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    expect(wsInstances.length).toBe(1);
    expect(wsInstances[0].url).toContain(
      "/sessions/pdo-run1-impl-iter-1/pty",
    );
    // Through the probe, reattached only after a drop, a silence of 30 s
    // counting as one (ADR-0083).
    expect(probedOpens).toEqual([
      {
        path: expect.stringContaining("/sessions/pdo-run1-impl-iter-1/pty"),
        options: { reconnect: "after-drop", silenceMs: 30_000 },
      },
    ]);
  });

  it("marks the terminal ready at its first byte, once", async () => {
    const mark = vi.spyOn(performance, "mark");
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    await new Promise((r) => setTimeout(r, 10));
    const ws = wsInstances[0];
    expect(mark).not.toHaveBeenCalledWith("terminal:pret");
    act(() => {
      ws.fireEvent("message", { data: new Uint8Array([104, 105]).buffer });
      ws.fireEvent("message", { data: new Uint8Array([33]).buffer });
    });
    expect(mark.mock.calls.filter(([name]) => name === "terminal:pret")).toHaveLength(1);
    mark.mockRestore();
  });

  it("displays session name in toolbar", () => {
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    expect(
      screen.getByText("pdo-run1-impl-iter-1"),
    ).toBeInTheDocument();
  });

  it("shows expand button and fires onExpand callback", () => {
    const onExpand = vi.fn();
    render(
      <TmuxTerminal
        session="pdo-run1-impl-iter-1"
        onExpand={onExpand}
      />,
    );
    const btn = screen.getByTestId("term-expand");
    expect(btn).toBeInTheDocument();
    fireEvent.click(btn);
    expect(onExpand).toHaveBeenCalledTimes(1);
  });

  // #44: the collapse button names the enlarged view's three exits.
  it("names the exits on the collapse button when expanded", () => {
    const { rerender } = render(
      <TmuxTerminal session="pdo-run1-impl-iter-1" onExpand={() => {}} />,
    );
    expect(screen.getByTestId("term-expand")).toHaveAccessibleName("Expand terminal");
    rerender(<TmuxTerminal session="pdo-run1-impl-iter-1" expanded onExpand={() => {}} />);
    // Its tooltip adds the shortcut: « Collapse terminal (Esc) ».
    expect(screen.getByTestId("term-expand")).toHaveAccessibleName("Collapse terminal");
  });

  // #44: the enlarged node terminal puts the node's identity at the head of
  // the toolbar and its completion gestures before Copy.
  it("renders the identity and action slots in the toolbar, in place of the connection dot", () => {
    render(
      <TmuxTerminal
        session="pdo-run1-impl-iter-1"
        title="US 5 › design"
        toolbarIdentity={<span data-testid="slot-identity">design</span>}
        toolbarActions={<button data-testid="slot-action">go</button>}
      />,
    );
    const toolbar = screen.getByTestId("term-toolbar");
    const identity = within(toolbar).getByTestId("slot-identity");
    const action = within(toolbar).getByTestId("slot-action");
    // « Identité du terminal »: with an identity, the session name is a chip, not the title.
    expect(within(toolbar).queryByText("pdo-run1-impl-iter-1")).not.toBeInTheDocument();
    const session = within(toolbar).getByTestId("term-session-chip");
    const copy = within(toolbar).getByTestId("term-copy");
    // identity → session chip → … → action → Copy
    expect(identity.compareDocumentPosition(session) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(action.compareDocumentPosition(copy) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // The connection dot gives way to the identity's own status dot.
    expect(toolbar.firstElementChild).toBe(identity);
  });

  it("copies the tmux session name from its chip", async () => {
    const execCommand = vi.fn(() => true);
    Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" title="US 5 › impl" />);
    const chip = screen.getByTestId("term-session-chip");
    fireEvent.click(chip);
    await waitFor(() => expect(chip).toHaveAttribute("data-feedback", "copied"));
    expect(execCommand).toHaveBeenCalledWith("copy");
    expect(chip).toHaveAccessibleName("Session name copied");
    // The tooltip closes on the click: the bar itself says the copy happened.
    expect(screen.getByTestId("term-session-notice")).toHaveTextContent("Session name copied");
    expect(screen.getByTestId("term-session-notice")).toHaveAttribute("role", "status");
  });

  // In a narrow split pane, a notice in the bar's flow squeezed the identity for 1.5 s:
  // it overlays the bar from inside the chip's anchor instead.
  it("shows the copy notice out of the bar's flow, anchored to the chip", async () => {
    Object.defineProperty(document, "execCommand", { value: vi.fn(() => true), configurable: true });
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" title="US 5 › impl" />);
    const chip = screen.getByTestId("term-session-chip");
    fireEvent.click(chip);
    const notice = await screen.findByTestId("term-session-notice");
    expect(notice).toHaveClass("ri-term-bar__copy-notice");
    expect(notice.parentElement).toHaveClass("ri-term-bar__chip");
    expect(notice.parentElement).toContainElement(chip);
    expect(notice.parentElement?.parentElement).toBe(screen.getByTestId("term-toolbar"));
  });

  it("says nothing beside the chip before a copy", () => {
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" title="US 5 › impl" />);
    expect(screen.queryByTestId("term-session-notice")).not.toBeInTheDocument();
  });

  // The support agent's « End session » closes the bar, after a rule.
  it("puts the end slot last, after Copy and Collapse", () => {
    render(
      <TmuxTerminal
        session="pdo-support-operator"
        expanded
        onExpand={() => {}}
        toolbarEnd={<button data-testid="slot-end">end</button>}
      />,
    );
    const toolbar = screen.getByTestId("term-toolbar");
    const end = within(toolbar).getByTestId("slot-end");
    const collapse = within(toolbar).getByTestId("term-expand");
    expect(collapse.compareDocumentPosition(end) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const detach = within(toolbar).getByTestId("term-detach");
    expect(detach.compareDocumentPosition(end) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(end.parentElement?.lastElementChild).toBe(end);
    expect(end.previousElementSibling).toHaveClass("ri-term-bar__sep");
  });

  it("keeps the plain toolbar without slots", () => {
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    const toolbar = screen.getByTestId("term-toolbar");
    // The mode icon leads, then the session and who drives it.
    expect(toolbar.firstElementChild?.tagName.toLowerCase()).toBe("svg");
    expect(within(toolbar).getByTestId("term-mode")).toBeInTheDocument();
  });

  it("shows detach button", () => {
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    expect(screen.getByTestId("term-detach")).toBeInTheDocument();
  });

  it("sends resize message on WebSocket open", async () => {
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    await new Promise((r) => setTimeout(r, 10));

    const ws = wsInstances[0];
    const resizeMsgs = ws.sent.filter((s) => {
      if (typeof s === "string") {
        try {
          return JSON.parse(s).type === "resize";
        } catch {
          return false;
        }
      }
      return false;
    });
    expect(resizeMsgs.length).toBeGreaterThanOrEqual(1);
  });

  // Regression: FitAddon.proposeDimensions() can momentarily return zero
  // (e.g. while the container is still animating in). The daemon rejected
  // any cols/rows=0 resize and historically wrote the JSON text into the
  // PTY as user keystrokes, polluting the focused input. The frontend must
  // not even send these in the first place.
  it("does not send a resize message when proposeDimensions returns zero cols", async () => {
    proposeDimensionsImpl.current = () => ({ cols: 0, rows: 24 });
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    await new Promise((r) => setTimeout(r, 10));

    const ws = wsInstances[0];
    const resizeMsgs = ws.sent.filter(
      (s) => typeof s === "string" && s.includes("\"resize\""),
    );
    expect(resizeMsgs).toHaveLength(0);
  });

  it("does not send a resize message when proposeDimensions returns zero rows", async () => {
    proposeDimensionsImpl.current = () => ({ cols: 80, rows: 0 });
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    await new Promise((r) => setTimeout(r, 10));

    const ws = wsInstances[0];
    const resizeMsgs = ws.sent.filter(
      (s) => typeof s === "string" && s.includes("\"resize\""),
    );
    expect(resizeMsgs).toHaveLength(0);
  });

  it("does not send a resize message when proposeDimensions returns undefined", async () => {
    proposeDimensionsImpl.current = () => undefined;
    render(<TmuxTerminal session="pdo-run1-impl-iter-1" />);
    await new Promise((r) => setTimeout(r, 10));

    const ws = wsInstances[0];
    const resizeMsgs = ws.sent.filter(
      (s) => typeof s === "string" && s.includes("\"resize\""),
    );
    expect(resizeMsgs).toHaveLength(0);
  });

  it("initializes xterm.js Terminal with correct theme", () => {
    render(<TmuxTerminal session="test-session" />);
    expect(mockTerminalCalls.length).toBe(1);
    const config = mockTerminalCalls[0][0] as Record<string, unknown>;
    expect(config.cursorBlink).toBe(true);
    const theme = config.theme as Record<string, string>;
    // An always-dark screen, whatever the theme of the interface.
    expect(theme.background).toBe("#0b0b0d");
    expect(theme.foreground).toBe("#aeb1b5");
  });

  it("wheel event scrolls xterm buffer instead of propagating", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];

    const wheelEvent = new WheelEvent("wheel", {
      deltaY: -100,
      bubbles: true,
      cancelable: true,
    });
    const preventDefaultSpy = vi.spyOn(wheelEvent, "preventDefault");
    container.dispatchEvent(wheelEvent);

    expect(term.scrollLines).toHaveBeenCalled();
    expect(preventDefaultSpy).toHaveBeenCalled();
  });

  it("wheel down scrolls buffer forward", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];
    term.buffer.active.viewportY = 10;
    term.buffer.active.baseY = 50;

    container.dispatchEvent(
      new WheelEvent("wheel", { deltaY: 100, bubbles: true, cancelable: true }),
    );

    const arg = term.scrollLines.mock.calls[0][0] as number;
    expect(arg).toBeGreaterThan(0);
  });

  it("wheel up scrolls buffer backward", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];

    container.dispatchEvent(
      new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true }),
    );

    const arg = term.scrollLines.mock.calls[0][0] as number;
    expect(arg).toBeLessThan(0);
  });

  it("does not intercept wheel with Ctrl modifier (browser zoom)", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];

    container.dispatchEvent(
      new WheelEvent("wheel", {
        deltaY: -100,
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );

    expect(term.scrollLines).not.toHaveBeenCalled();
  });

  it("does not intercept wheel with Shift modifier (horizontal scroll)", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];

    container.dispatchEvent(
      new WheelEvent("wheel", {
        deltaY: -100,
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );

    expect(term.scrollLines).not.toHaveBeenCalled();
  });

  it("preempts inner xterm wheel handler via capture-phase listener", () => {
    // Real wheel events fire on xterm's inner .xterm-screen / .xterm-viewport
    // child, not on the outer container. xterm.js registers a wheel handler on
    // its viewport that — in alt-screen + DECCKM — translates wheel into
    // arrow-key escape bytes pushed straight to the PTY. Our handler must run
    // *before* xterm's, which means capture phase on the container so that
    // stopImmediatePropagation suppresses xterm's handler.
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");

    const innerViewport = document.createElement("div");
    container.appendChild(innerViewport);
    const xtermInnerHandler = vi.fn();
    innerViewport.addEventListener("wheel", xtermInnerHandler);

    innerViewport.dispatchEvent(
      new WheelEvent("wheel", {
        deltaY: -100,
        bubbles: true,
        cancelable: true,
      }),
    );

    expect(xtermInnerHandler).not.toHaveBeenCalled();
  });

  it("lets wheel events through when mouse tracking is active", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];
    term.modes.mouseTrackingMode = "vt200";

    const wheelEvent = new WheelEvent("wheel", {
      deltaY: -100,
      bubbles: true,
      cancelable: true,
    });
    const preventDefaultSpy = vi.spyOn(wheelEvent, "preventDefault");
    container.dispatchEvent(wheelEvent);

    expect(preventDefaultSpy).not.toHaveBeenCalled();
    expect(term.scrollLines).not.toHaveBeenCalled();
  });

  it("lets wheel events through in alt-screen when mouse tracking is active", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];
    term.buffer.active.type = "alternate";
    term.modes.mouseTrackingMode = "any";

    const wheelEvent = new WheelEvent("wheel", {
      deltaY: -100,
      bubbles: true,
      cancelable: true,
    });
    const preventDefaultSpy = vi.spyOn(wheelEvent, "preventDefault");
    container.dispatchEvent(wheelEvent);

    expect(preventDefaultSpy).not.toHaveBeenCalled();
    expect(term.scrollLines).not.toHaveBeenCalled();
  });

  it("suppresses wheel silently in alt-screen mode (no scrollback to scroll)", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];
    term.buffer.active.type = "alternate";

    const wheelEvent = new WheelEvent("wheel", {
      deltaY: -100,
      bubbles: true,
      cancelable: true,
    });
    const preventDefaultSpy = vi.spyOn(wheelEvent, "preventDefault");
    container.dispatchEvent(wheelEvent);

    expect(preventDefaultSpy).toHaveBeenCalled();
    expect(term.scrollLines).not.toHaveBeenCalled();
  });

  it("suppresses wheel event even when no scrollback remains", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    const term = mockTerminalInstances[0];
    term.buffer.active.viewportY = 0;
    term.buffer.active.baseY = 0;
    term.buffer.normal.baseY = 0;

    const wheelEvent = new WheelEvent("wheel", {
      deltaY: -100,
      bubbles: true,
      cancelable: true,
    });
    const preventDefaultSpy = vi.spyOn(wheelEvent, "preventDefault");
    container.dispatchEvent(wheelEvent);

    expect(preventDefaultSpy).toHaveBeenCalled();
  });

  it("does not pin xterm container to a hardcoded height (collapsed state)", () => {
    render(<TmuxTerminal session="test-session" />);
    const container = screen.getByTestId("xterm-container");
    expect(container.style.height).toBe("");
    expect(container.className).toContain("flex-1");
  });

  it("xterm container is flex-1 in expanded state too", () => {
    render(<TmuxTerminal session="test-session" expanded />);
    const container = screen.getByTestId("xterm-container");
    expect(container.style.height).toBe("");
    expect(container.className).toContain("flex-1");
  });

  it("wrapper grows to fill its parent in both states", () => {
    const { rerender } = render(
      <TmuxTerminal session="test-session" expanded={false} />,
    );
    expect(screen.getByTestId("tmux-terminal").className).toContain("flex-1");
    rerender(<TmuxTerminal session="test-session" expanded />);
    expect(screen.getByTestId("tmux-terminal").className).toContain("flex-1");
  });

  // #617 — the frozen pane on the primary surface. Before this, a finished node's
  // terminal opened a PTY onto a session the daemon had already reaped, so the
  // browser showed `disconnected` over tmux's `can't find session:` — while
  // `GET …/pane` was serving the snapshot the whole time, to nobody.
  describe("a session that is not up yet (CORE-744)", () => {
    it("opens no socket and says it waits, its toolbar in place, then attaches", () => {
      const onExpand = vi.fn();
      const { rerender } = render(<TmuxTerminal session="s1" unattached="starting" expanded onExpand={onExpand} />);
      expect(wsInstances).toHaveLength(0);
      expect(screen.getByTestId("term-starting")).toHaveTextContent("The terminal opens once the session starts");
      expect(screen.queryByTestId("term-veil")).toBeNull();
      expect(screen.getByTestId("term-mode")).toHaveTextContent("starting");
      expect(screen.queryByTestId("term-detach"), "no session to open in a window").toBeNull();
      fireEvent.click(screen.getByTestId("term-expand"));
      expect(onExpand).toHaveBeenCalledTimes(1);

      rerender(<TmuxTerminal session="s1" expanded onExpand={onExpand} />);
      expect(wsInstances).toHaveLength(1);
      expect(screen.queryByTestId("term-starting")).toBeNull();
    });

    it("opens no socket either while its session is set aside, and says what it waits for", () => {
      const { rerender } = render(<TmuxTerminal session="s1" unattached="set_aside" />);
      expect(wsInstances).toHaveLength(0);
      expect(screen.getByTestId("term-starting")).toHaveTextContent("The terminal opens once the session resumes");
      expect(screen.queryByTestId("term-veil")).toBeNull();
      expect(screen.getByTestId("term-mode")).toHaveTextContent("set aside");
      expect(screen.queryByTestId("term-detach")).toBeNull();
      rerender(<TmuxTerminal session="s1" />);
      expect(wsInstances).toHaveLength(1);
      expect(screen.queryByTestId("term-starting")).toBeNull();
    });

    it("says nothing while its state is asked", () => {
      render(<TmuxTerminal session="s1" unattached="probing" />);
      expect(wsInstances).toHaveLength(0);
      expect(screen.queryByTestId("term-starting")).toBeNull();
    });
  });

  describe("a connection that falls (ADR-0083 §5)", () => {
    const paneSource = { runId: "run-1", nodeId: "impl", iter: 1 };
    const GRACE = 2_000;
    const opened = () =>
      act(() => {
        vi.advanceTimersByTime(10);
      });
    /** The probe reports the socket down (closed, silent for 30 s, or
     *  offline), and the grace runs out. */
    const fall = (index = 0) => {
      act(() => probedStates[index]("hors_ligne"));
      act(() => {
        vi.advanceTimersByTime(GRACE);
      });
    };
    const live = (status = "running", sessionStart?: string | null) => (
      <TmuxTerminal
        session="pdo-run-1-impl-iter-1"
        status={status}
        paneSource={paneSource}
        sessionStart={sessionStart}
      />
    );

    beforeEach(() => {
      vi.useFakeTimers();
      probedOpens.length = 0;
      probedStates.length = 0;
    });
    afterEach(() => {
      vi.useRealTimers();
    });

    it("veils a live terminal whose connection fell, with Reconnect", () => {
      render(live());
      opened();
      expect(screen.queryByTestId("term-veil")).toBeNull();

      act(() => probedStates[0]("hors_ligne"));
      // Not at once: a settling node closes its socket before its status arrives.
      expect(screen.queryByTestId("term-veil")).toBeNull();
      act(() => {
        vi.advanceTimersByTime(GRACE);
      });
      const veil = screen.getByTestId("term-veil");
      expect(veil).toHaveTextContent("Terminal connection closed");
      expect(within(veil).getByTestId("term-reconnect")).toHaveTextContent("Reconnect");
    });

    it("does not veil a terminal that never opened", () => {
      render(live());
      fall();
      expect(screen.queryByTestId("term-veil")).toBeNull();
    });

    it("does not veil a connection back within the grace", () => {
      render(live());
      opened();
      act(() => probedStates[0]("hors_ligne"));
      act(() => probedStates[0]("ouvert"));
      act(() => {
        vi.advanceTimersByTime(GRACE);
      });
      expect(screen.queryByTestId("term-veil")).toBeNull();
    });

    it("lifts the veil once the probe reopened the socket on its own", () => {
      render(live());
      opened();
      fall();
      expect(screen.getByTestId("term-veil")).toBeInTheDocument();
      act(() => probedStates[0]("ouvert"));
      expect(screen.queryByTestId("term-veil")).toBeNull();
      expect(probedOpens).toHaveLength(1);
    });

    it("opens a fresh socket on Reconnect, in the same xterm, the veil up until it opens", () => {
      render(live());
      opened();
      fall();
      fireEvent.click(screen.getByTestId("term-reconnect"));
      expect(probedOpens).toHaveLength(2);
      expect(probedOpens[1].path).toContain("/sessions/pdo-run-1-impl-iter-1/pty");
      // The pane stays readable under the veil: no new terminal.
      expect(mockTerminalInstances).toHaveLength(1);
      expect(screen.getByTestId("term-veil")).toBeInTheDocument();
      opened();
      expect(screen.queryByTestId("term-veil")).toBeNull();
      // What the new socket receives goes to the same xterm.
      act(() => wsInstances[1].fireEvent("message", { data: "back" }));
      expect(mockTerminalInstances[0].write).toHaveBeenCalledWith("back");
    });

    it("reconnects at once when the tab shows again, or the network is back", () => {
      render(live());
      opened();
      fall();
      act(() => {
        document.dispatchEvent(new Event("visibilitychange"));
      });
      expect(probedOpens).toHaveLength(2);
      act(() => {
        window.dispatchEvent(new Event("online"));
      });
      expect(probedOpens).toHaveLength(3);
      opened();
      // Unveiled: the tab and the network no longer reconnect anything.
      act(() => {
        window.dispatchEvent(new Event("online"));
      });
      expect(probedOpens).toHaveLength(3);
    });

    it("does not veil a node that settled under the user's eyes, its status arriving after the close", () => {
      // Settled, the fallen terminal reads the pane the daemon froze.
      fetchPaneMock.mockResolvedValue({ content: "", session_name: "pdo-run-1-impl-iter-1", resumed: false, stale: false, source: "snapshot" });
      const { rerender } = render(live());
      opened();
      act(() => probedStates[0]("hors_ligne"));
      act(() => {
        vi.advanceTimersByTime(500);
      });
      rerender(live("completed"));
      act(() => {
        vi.advanceTimersByTime(GRACE);
      });
      expect(screen.queryByTestId("term-veil")).toBeNull();
    });

    it("shows the frozen pane of a node that settled under the user's eyes, not a disconnected terminal", async () => {
      fetchPaneMock.mockResolvedValue({
        content: "all done",
        session_name: "pdo-run-1-impl-iter-1",
        resumed: false,
        stale: false,
        source: "snapshot",
      });
      const { rerender } = render(live());
      opened();
      expect(fetchPaneMock).not.toHaveBeenCalled();
      // The daemon reaps the session (its socket closes), then the status arrives.
      act(() => probedStates[0]("hors_ligne"));
      rerender(live("completed"));
      await act(async () => {
        await Promise.resolve();
      });
      expect(fetchPaneMock).toHaveBeenCalledWith("run-1", "impl", 1);
      expect(screen.getByText("snapshot · session reaped")).toBeInTheDocument();
      expect(screen.queryByText("disconnected")).toBeNull();
    });

    it("keeps the live buffer of a settled node while its socket is still open", () => {
      const { rerender } = render(live());
      opened();
      rerender(live("completed"));
      expect(fetchPaneMock).not.toHaveBeenCalled();
    });

    /**
     * FP of CORE-227: a node's session died, `pdo node restart` brought it back
     * under the same name, and the terminal stayed on « Terminal connection
     * closed » until Reconnect. The node going live again is the session
     * coming back: the terminal reconnects by itself.
     */
    it("reconnects by itself when the node goes live again", () => {
      const { rerender } = render(live());
      opened();
      fall();
      expect(screen.getByTestId("term-veil")).toBeInTheDocument();

      rerender(live("interrupted"));
      expect(probedOpens).toHaveLength(1);

      rerender(live("running"));
      expect(probedOpens).toHaveLength(2);
      expect(probedOpens[1].path).toContain("/sessions/pdo-run-1-impl-iter-1/pty");
      opened();
      expect(screen.queryByTestId("term-veil")).toBeNull();
    });

    it("opens one socket, unveiled, when a node stopped after its connection fell runs again", async () => {
      fetchPaneMock.mockResolvedValue({ content: "", session_name: "pdo-run-1-impl-iter-1", resumed: false, stale: false, source: "snapshot" });
      const { rerender } = render(live());
      opened();
      fall();
      rerender(live("stopped"));
      await act(async () => {
        await Promise.resolve();
      });
      expect(screen.getByText("snapshot · session reaped")).toBeInTheDocument();

      rerender(live("running"));
      expect(probedOpens).toHaveLength(2);
      expect(screen.queryByTestId("term-veil")).toBeNull();
    });

    it("does not reconnect on a status that is not the session coming back", () => {
      const { rerender } = render(live());
      opened();
      fall();
      rerender(live("awaiting_user"));
      rerender(live("awaiting_user"));
      // running → awaiting_user is the same session asking a question: no new socket.
      expect(probedOpens).toHaveLength(1);
    });

    /**
     * CORE-653: Restart clean on a running node kills its session and starts a
     * new one under the same name; the daemon closes the socket cleanly and the
     * status never leaves `running`. The iteration's new start is the session
     * coming back: the terminal reconnects once the fallen socket's grace is
     * over, without Reconnect.
     */
    describe("a live session restarted in place (CORE-653)", () => {
      const T1 = "2026-12-24T11:49:22.204Z";
      const T2 = "2026-12-24T11:49:28.334Z";

      it("reconnects at the end of the grace when the new start arrives before the veil", () => {
        const { rerender } = render(live("running", T1));
        opened();
        act(() => probedStates[0]("hors_ligne"));
        rerender(live("running", T2));
        // Not yet: the new session may not exist when its start is recorded.
        expect(probedOpens).toHaveLength(1);
        act(() => {
          vi.advanceTimersByTime(GRACE);
        });
        expect(probedOpens).toHaveLength(2);
        expect(probedOpens[1].path).toContain("/sessions/pdo-run-1-impl-iter-1/pty");
        opened();
        expect(screen.queryByTestId("term-veil")).toBeNull();
      });

      it("reconnects at once when the new start arrives after the veil", () => {
        const { rerender } = render(live("running", T1));
        opened();
        fall();
        expect(screen.getByTestId("term-veil")).toBeInTheDocument();
        rerender(live("running", T2));
        expect(probedOpens).toHaveLength(2);
        opened();
        expect(screen.queryByTestId("term-veil")).toBeNull();
      });

      it("does not reconnect when the start stays the same across running and awaiting_user", () => {
        const { rerender } = render(live("running", T1));
        opened();
        fall();
        rerender(live("awaiting_user", T1));
        rerender(live("running", T1));
        expect(probedOpens).toHaveLength(1);
      });

      it("does not reconnect a socket that never fell when the start changes", () => {
        const { rerender } = render(live("running", T1));
        opened();
        rerender(live("running", T2));
        act(() => {
          vi.advanceTimersByTime(GRACE * 3);
        });
        expect(probedOpens).toHaveLength(1);
      });

      it("forgets a comeback seen for another session", () => {
        const { rerender } = render(live("running", T1));
        opened();
        act(() => probedStates[0]("hors_ligne"));
        rerender(live("running", T2));
        rerender(
          <TmuxTerminal session="pdo-run-1-impl-iter-2" status="running" paneSource={paneSource} sessionStart={T2} />,
        );
        const opens = probedOpens.length;
        act(() => {
          vi.advanceTimersByTime(GRACE);
        });
        // The new session's own attach only, no reconnect carried over.
        expect(probedOpens).toHaveLength(opens);
      });

      it("forgets a comeback once the node is no longer live", () => {
        const { rerender } = render(live("running", T1));
        opened();
        rerender(live("running", T2));
        rerender(live("interrupted", T2));
        act(() => probedStates[0]("hors_ligne"));
        act(() => {
          vi.advanceTimersByTime(GRACE);
        });
        expect(probedOpens).toHaveLength(1);
      });

      it("does not take a switch to another session, with another start, for a comeback", () => {
        const { rerender } = render(live("running", T1));
        opened();
        const iter2 = (start: string) => (
          <TmuxTerminal session="pdo-run-1-impl-iter-2" status="running" paneSource={paneSource} sessionStart={start} />
        );
        rerender(iter2(T2));
        const opens = probedOpens.length;
        act(() => probedStates[opens - 1]("hors_ligne"));
        act(() => {
          vi.advanceTimersByTime(GRACE);
        });
        // Its socket fell for real: veiled, nothing reopened behind the user's back.
        expect(probedOpens).toHaveLength(opens);
      });
    });

    it("never writes the daemon's beat into the pane", () => {
      render(live());
      opened();
      act(() => {
        wsInstances[0].fireEvent("message", { data: '{"type":"heartbeat"}' });
        wsInstances[0].fireEvent("message", { data: "plain text" });
      });
      const written = mockTerminalInstances[0].write.mock.calls.map((c) => c[0]);
      expect(written).toEqual(["plain text"]);
    });
  });

  describe("frozen pane of a reaped iteration", () => {
    const paneSource = { runId: "run-1", nodeId: "cop", iter: 1 };

    function frozenPane(content: string) {
      fetchPaneMock.mockResolvedValue({
        content,
        session_name: "pdo-run-1-cop-iter-1",
        resumed: false,
        stale: false,
        source: "snapshot",
      });
    }

    it("reads the pane instead of attaching, for a completed node", async () => {
      frozenPane("❯ ");
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={paneSource}
        />,
      );
      await waitFor(() => expect(fetchPaneMock).toHaveBeenCalledWith("run-1", "cop", 1));
      expect(wsInstances).toHaveLength(0);
    });

    it("writes the snapshot into the terminal, newlines translated for xterm", async () => {
      frozenPane("first line\nsecond line\n");
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={paneSource}
        />,
      );
      await waitFor(() => {
        expect(mockTerminalInstances).toHaveLength(1);
        const written = mockTerminalInstances[0].write.mock.calls
          .map((c) => c[0])
          .join("");
        // A bare \n moves down without returning: every line would start where the
        // previous one ended.
        expect(written).toBe("first line\r\nsecond line");
      });
    });

    // CORE-232: tmux captures the whole pane, so a script's few lines come with the
    // empty rows under them. Written as is, they overflowed the folded terminal's 20
    // rows, and xterm, bottom-aligned, showed the empty rows with the lines in its
    // scrollback: a black pane.
    it("drops the empty rows under the last line, so the lines show at the top", async () => {
      frozenPane(["about to fail", "", "boom", ...Array(22).fill(""), "   ", "\x1b[0m", ""].join("\n"));
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="failed"
          paneSource={paneSource}
        />,
      );
      await waitFor(() => {
        expect(mockTerminalInstances).toHaveLength(1);
        const written = mockTerminalInstances[0].write.mock.calls
          .map((c) => c[0])
          .join("");
        expect(written).toBe("about to fail\r\n\r\nboom");
      });
    });

    it("keeps a last row painted with a background colour: a TUI's bar is not empty", async () => {
      frozenPane(["❯ ", "\x1b[44m      \x1b[0m", ""].join("\n"));
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={paneSource}
        />,
      );
      await waitFor(() => {
        expect(mockTerminalInstances).toHaveLength(1);
        const written = mockTerminalInstances[0].write.mock.calls
          .map((c) => c[0])
          .join("");
        expect(written).toBe("❯ \r\n\x1b[44m      \x1b[0m");
      });
    });

    it("says the pane is a snapshot and offers no detach", async () => {
      frozenPane("❯ ");
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={paneSource}
        />,
      );
      expect(await screen.findByText("snapshot · session reaped")).toBeInTheDocument();
      // Attaching an OS terminal to a reaped session can only fail.
      expect(screen.queryByTestId("term-detach")).toBeNull();
    });

    // ADR-0133: a node set aside still reads `awaiting_user`, its session stopped all the same.
    it("reads the last screen of a node set aside, says why, and puts its footer under it", async () => {
      frozenPane("❯ ");
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="awaiting_user"
          paneSource={paneSource}
          held={{ as: "set aside", footer: <div data-testid="held-foot">Read-only</div> }}
        />,
      );
      expect(await screen.findByText("snapshot · set aside")).toBeInTheDocument();
      expect(fetchPaneMock).toHaveBeenCalledWith("run-1", "cop", 1);
      expect(wsInstances).toHaveLength(0);
      expect(screen.getByTestId("held-foot")).toBeInTheDocument();
      expect(screen.queryByTestId("term-detach")).toBeNull();
    });

    it("attaches again once the node set aside is resumed", async () => {
      frozenPane("❯ ");
      const { rerender } = render(
        <TmuxTerminal session="pdo-run-1-cop-iter-1" status="awaiting_user" paneSource={paneSource} held={{ as: "set aside" }} />,
      );
      expect(await screen.findByText("snapshot · set aside")).toBeInTheDocument();
      rerender(<TmuxTerminal session="pdo-run-1-cop-iter-1" status="awaiting_user" paneSource={paneSource} held={null} />);
      await waitFor(() => expect(wsInstances).toHaveLength(1));
      expect(screen.queryByText("snapshot · set aside")).toBeNull();
    });

    it("says so plainly when no pane was kept", async () => {
      fetchPaneMock.mockResolvedValue({
        content: "Session no longer available",
        session_name: "pdo-run-1-cop-iter-1",
        resumed: false,
        stale: false,
        source: "unavailable",
      });
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={paneSource}
        />,
      );
      // Waits for the read, not a fixed delay: a loaded machine takes longer.
      expect(await screen.findByText("no pane kept")).toBeInTheDocument();
      expect(wsInstances).toHaveLength(0);
    });

    it("attaches after all when the daemon reports the session still live", async () => {
      fetchPaneMock.mockResolvedValue({
        content: "still here",
        session_name: "pdo-run-1-cop-iter-1",
        resumed: false,
        stale: false,
        source: "live",
      });
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="stale"
          paneSource={paneSource}
        />,
      );

      await waitFor(() => {
        expect(wsInstances).toHaveLength(1);
        expect(screen.getByTestId("term-detach")).toBeInTheDocument();
      });
    });

    it("never probes a live node — the live path is untouched", async () => {
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="running"
          paneSource={paneSource}
        />,
      );
      await new Promise((r) => setTimeout(r, 10));

      expect(fetchPaneMock).not.toHaveBeenCalled();
      expect(wsInstances).toHaveLength(1);
    });

    it("never probes without a pane source — the Run shell has no node identity", async () => {
      render(<TmuxTerminal session="pdo-run-1-shell" status="completed" />);
      await new Promise((r) => setTimeout(r, 10));

      expect(fetchPaneMock).not.toHaveBeenCalled();
      expect(wsInstances).toHaveLength(1);
    });

    it("re-enters the live path when a retry gives the node a new session", async () => {
      frozenPane("the old conversation");
      const { rerender } = render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={paneSource}
        />,
      );
      await new Promise((r) => setTimeout(r, 10));
      expect(wsInstances).toHaveLength(0);

      // Retry spawns iteration 2 — a new session name, and a live one.
      rerender(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-2"
          status="running"
          paneSource={{ runId: "run-1", nodeId: "cop", iter: 2 }}
        />,
      );
      await new Promise((r) => setTimeout(r, 10));

      expect(wsInstances).toHaveLength(1);
      expect(wsInstances[0].url).toContain("/sessions/pdo-run-1-cop-iter-2/pty");
    });

    // Cancel, then `pdo run reopen`: the node runs again at the same iteration, so
    // under the same session name. The terminal open on it stayed on the snapshot.
    describe("a reaped iteration that runs again", () => {
      const shown = (status: string, held: { as: string } | null = null) => (
        <TmuxTerminal session="pdo-run-1-cop-iter-1" status={status} paneSource={paneSource} held={held} />
      );

      it.each(["running", "awaiting_user"])("attaches to the new session once the node is %s", async (status) => {
        frozenPane("the old conversation");
        const { rerender } = render(shown("stopped"));
        expect(await screen.findByText("snapshot · session reaped")).toBeInTheDocument();

        // Not live yet: the reopened node waits to be launched.
        rerender(shown("pending"));
        expect(wsInstances).toHaveLength(0);

        rerender(shown(status));
        expect(wsInstances).toHaveLength(1);
        expect(wsInstances[0].url).toContain("/sessions/pdo-run-1-cop-iter-1/pty");
        expect(screen.queryByText("snapshot · session reaped")).toBeNull();
        // Reading the pane of a live node may launch its agent: never asked.
        expect(fetchPaneMock).toHaveBeenCalledTimes(1);
      });

      it("ignores the snapshot that arrives after the node runs again", async () => {
        let answer: (pane: unknown) => void = () => {};
        fetchPaneMock.mockReturnValue(new Promise((resolve) => (answer = resolve)));
        const { rerender } = render(shown("stopped"));
        rerender(shown("running"));
        await act(async () => answer({ content: "old", source: "snapshot" }));
        expect(wsInstances).toHaveLength(1);
        expect(screen.queryByText("snapshot · session reaped")).toBeNull();
      });

      it("keeps the last screen of a node set aside, whatever its status becomes", async () => {
        frozenPane("❯ ");
        const { rerender } = render(shown("awaiting_user", { as: "set aside" }));
        expect(await screen.findByText("snapshot · set aside")).toBeInTheDocument();
        rerender(shown("running", { as: "set aside" }));
        expect(screen.getByText("snapshot · set aside")).toBeInTheDocument();
        expect(wsInstances).toHaveLength(0);
      });
    });

    it("probes once, not once per parent render tick", async () => {
      // The detail panel re-renders on every I/O poll. A probe keyed on the
      // `paneSource` object identity would cancel and restart forever.
      frozenPane("❯ ");
      const { rerender } = render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={{ runId: "run-1", nodeId: "cop", iter: 1 }}
        />,
      );
      for (let i = 0; i < 3; i++) {
        rerender(
          <TmuxTerminal
            session="pdo-run-1-cop-iter-1"
            status="completed"
            paneSource={{ runId: "run-1", nodeId: "cop", iter: 1 }}
          />,
        );
        await new Promise((r) => setTimeout(r, 2));
      }
      expect(fetchPaneMock).toHaveBeenCalledTimes(1);
    });
  });

  // #772: tmux mouse mode makes xterm.js report drags to the pty instead of
  // selecting. The pane rewrites a plain mousedown into the "force selection"
  // form (Shift on non-mac) before xterm sees it, so the browser owns the drag.
  describe("copy/paste (#772)", () => {
    const originalPlatform = Object.getOwnPropertyDescriptor(navigator, "platform");
    beforeEach(() => {
      Object.defineProperty(navigator, "platform", { value: "Linux x86_64", configurable: true });
    });
    afterEach(() => {
      if (originalPlatform) Object.defineProperty(navigator, "platform", originalPlatform);
    });

    it("rewrites a plain mousedown into a Shift+mousedown when mouse tracking is active", () => {
      render(<TmuxTerminal session="test-session" />);
      const term = mockTerminalInstances[0];
      term.modes.mouseTrackingMode = "drag";
      const container = screen.getByTestId("xterm-container");
      const seen: MouseEvent[] = [];
      container.addEventListener("mousedown", (e) => seen.push(e as MouseEvent));

      const original = new MouseEvent("mousedown", {
        bubbles: true,
        cancelable: true,
        button: 0,
        clientX: 40,
        clientY: 12,
      });
      container.dispatchEvent(original);

      expect(original.defaultPrevented).toBe(true);
      // The bubble listener only ever sees the forced clone.
      expect(seen).toHaveLength(1);
      expect(seen[0]).not.toBe(original);
      expect(seen[0].shiftKey).toBe(true);
      expect(seen[0].button).toBe(0);
      expect(seen[0].clientX).toBe(40);
    });

    it("leaves mousedown alone when mouse tracking is off", () => {
      render(<TmuxTerminal session="test-session" />);
      const container = screen.getByTestId("xterm-container");
      const seen: MouseEvent[] = [];
      container.addEventListener("mousedown", (e) => seen.push(e as MouseEvent));
      const original = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 });
      container.dispatchEvent(original);
      expect(seen).toEqual([original]);
      expect(original.defaultPrevented).toBe(false);
    });

    it("leaves a Shift+mousedown alone (already a forced selection)", () => {
      render(<TmuxTerminal session="test-session" />);
      mockTerminalInstances[0].modes.mouseTrackingMode = "drag";
      const container = screen.getByTestId("xterm-container");
      const seen: MouseEvent[] = [];
      container.addEventListener("mousedown", (e) => seen.push(e as MouseEvent));
      const original = new MouseEvent("mousedown", {
        bubbles: true,
        cancelable: true,
        button: 0,
        shiftKey: true,
      });
      container.dispatchEvent(original);
      expect(seen).toEqual([original]);
    });

    it("Ctrl+C with a selection copies it, without one it stays SIGINT", () => {
      const execCommand = vi.fn(() => true);
      const original = Object.getOwnPropertyDescriptor(document, "execCommand");
      Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });
      onTestFinished(() => {
        if (original) Object.defineProperty(document, "execCommand", original);
        else delete (document as { execCommand?: unknown }).execCommand;
      });
      render(<TmuxTerminal session="test-session" />);
      const term = mockTerminalInstances[0];
      expect(term.keyHandler).not.toBeNull();

      term.hasSelection.mockReturnValue(false);
      expect(term.keyHandler!(new KeyboardEvent("keydown", { key: "c", ctrlKey: true }))).toBe(true);
      expect(execCommand).not.toHaveBeenCalled();

      term.hasSelection.mockReturnValue(true);
      term.getSelection.mockReturnValue("  ls -la");
      const ctrlC = new KeyboardEvent("keydown", { key: "c", ctrlKey: true, cancelable: true });
      expect(term.keyHandler!(ctrlC)).toBe(false);
      // #1046: written right away and the key consumed — no wait on a native
      // copy event that macOS delivers after the selection is gone.
      expect(ctrlC.defaultPrevented).toBe(true);
      expect(execCommand).toHaveBeenCalledWith("copy");
      expect(term.clearSelection).toHaveBeenCalled();
    });

    // #1046: the text written is the cleaned selection, whatever the path.
    it("the shortcut writes the selection without Claude Code's margin", async () => {
      const writeText = vi.fn(() => Promise.resolve());
      Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
      try {
        render(<TmuxTerminal session="test-session" />);
        const term = mockTerminalInstances[0];
        term.hasSelection.mockReturnValue(true);
        term.getSelection.mockReturnValue("  sudo systemctl restart docker  ");
        term.keyHandler!(new KeyboardEvent("keydown", { key: "c", ctrlKey: true, cancelable: true }));
        await waitFor(() => expect(writeText).toHaveBeenCalledWith("sudo systemctl restart docker"));
      } finally {
        Object.defineProperty(navigator, "clipboard", { value: undefined, configurable: true });
      }
    });

    it("a native copy event (Ctrl+Shift+C, context menu) carries the cleaned selection", () => {
      render(<TmuxTerminal session="test-session" />);
      const term = mockTerminalInstances[0];
      term.hasSelection.mockReturnValue(true);
      term.getSelection.mockReturnValue("  services:\n    web: {}");
      const setData = vi.fn();
      const ev = new Event("copy", { bubbles: true, cancelable: true }) as ClipboardEvent;
      Object.defineProperty(ev, "clipboardData", { value: { setData } });
      screen.getByTestId("xterm-container").dispatchEvent(ev);
      expect(setData).toHaveBeenCalledWith("text/plain", "services:\n  web: {}");
      expect(ev.defaultPrevented).toBe(true);
    });

    // #1046: a drag that starts on the command's first character leaves the
    // first line's margin out; every path must give cleanCopiedText xterm's
    // 0-based selection start.
    describe("selection starting after the margin", () => {
      const copied = "ls -la\n  | grep pdo";
      const select = (term: MockTerminal, startX: number) => {
        term.hasSelection.mockReturnValue(true);
        term.getSelection.mockReturnValue(copied);
        term.getSelectionPosition.mockReturnValue({ start: { x: startX, y: 4 }, end: { x: 11, y: 5 } });
      };

      it.each([
        [2, "ls -la\n| grep pdo"],
        [0, copied],
      ])("the shortcut passes the start column (start.x = %i)", async (startX, expected) => {
        const writeText = vi.fn(() => Promise.resolve());
        Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
        try {
          render(<TmuxTerminal session="test-session" />);
          const term = mockTerminalInstances[0];
          select(term, startX);
          term.keyHandler!(new KeyboardEvent("keydown", { key: "c", ctrlKey: true, cancelable: true }));
          await waitFor(() => expect(writeText).toHaveBeenCalledWith(expected));
        } finally {
          Object.defineProperty(navigator, "clipboard", { value: undefined, configurable: true });
        }
      });

      it.each([
        [2, "ls -la\n| grep pdo"],
        [0, copied],
      ])("the Copy button passes the start column (start.x = %i)", async (startX, expected) => {
        const writeText = vi.fn(() => Promise.resolve());
        Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
        try {
          render(<TmuxTerminal session="test-session" />);
          const term = mockTerminalInstances[0];
          const btn = screen.getByTestId("term-copy") as HTMLButtonElement;
          select(term, startX);
          term.emitSelectionChange();
          await waitFor(() => expect(btn.disabled).toBe(false));
          fireEvent.click(btn);
          await waitFor(() => expect(writeText).toHaveBeenCalledWith(expected));
        } finally {
          Object.defineProperty(navigator, "clipboard", { value: undefined, configurable: true });
        }
      });

      it.each([
        [2, "ls -la\n| grep pdo"],
        [0, copied],
      ])("the native copy event passes the start column (start.x = %i)", (startX, expected) => {
        render(<TmuxTerminal session="test-session" />);
        const term = mockTerminalInstances[0];
        select(term, startX);
        const setData = vi.fn();
        const ev = new Event("copy", { bubbles: true, cancelable: true }) as ClipboardEvent;
        Object.defineProperty(ev, "clipboardData", { value: { setData } });
        screen.getByTestId("xterm-container").dispatchEvent(ev);
        expect(setData).toHaveBeenCalledWith("text/plain", expected);
      });
    });

    it("Ctrl+V is handed to the browser (paste) instead of sending ^V", () => {
      render(<TmuxTerminal session="test-session" />);
      const term = mockTerminalInstances[0];
      expect(term.keyHandler!(new KeyboardEvent("keydown", { key: "v", ctrlKey: true }))).toBe(false);
      // Plain keys and Ctrl+Shift+V (xterm's own paste path) pass through.
      expect(term.keyHandler!(new KeyboardEvent("keydown", { key: "a" }))).toBe(true);
      expect(
        term.keyHandler!(new KeyboardEvent("keydown", { key: "V", ctrlKey: true, shiftKey: true })),
      ).toBe(true);
    });

    it("uses a visible selection colour", () => {
      render(<TmuxTerminal session="test-session" />);
      const config = mockTerminalCalls[0][0] as { theme: { selectionBackground: string } };
      expect(config.theme.selectionBackground).not.toBe("#2a2d35");
      expect(config.theme.selectionBackground).toMatch(/^rgba\(59, 130, 246,/);
    });

    it("reads its palette again on a switch of Theme (ADR-0093)", () => {
      render(<TmuxTerminal session="test-session" />);
      const term = mockTerminalInstances[0];
      const root = document.documentElement.style;
      const ground = root.getPropertyValue("--term-background");
      root.setProperty("--term-background", "rgb(1 2 3)");
      try {
        act(() => setTheme("classic"));
        expect((term.options.theme as { background: string }).background).toBe("#010203");
      } finally {
        root.setProperty("--term-background", ground);
        act(() => setTheme("acogni"));
      }
    });

    it("Copy button is disabled without a selection and copies the selection when clicked", async () => {
      const execCommand = vi.fn(() => true);
      Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });
      render(<TmuxTerminal session="test-session" />);
      const term = mockTerminalInstances[0];
      const btn = screen.getByTestId("term-copy") as HTMLButtonElement;
      expect(btn.disabled).toBe(true);

      term.hasSelection.mockReturnValue(true);
      term.getSelection.mockReturnValue("PR: https://example/pull/1");
      term.emitSelectionChange();
      await waitFor(() => expect(btn.disabled).toBe(false));

      fireEvent.click(btn);
      await waitFor(() => expect(btn.dataset.feedback).toBe("copied"));
      expect(execCommand).toHaveBeenCalledWith("copy");
      expect(term.clearSelection).toHaveBeenCalled();
    });

    it("Copy button can be pressed again when the text just copied is selected again", async () => {
      const writeText = vi.fn(() => Promise.resolve());
      Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
      onTestFinished(() => {
        Object.defineProperty(navigator, "clipboard", { value: undefined, configurable: true });
      });
      render(<TmuxTerminal session="test-session" />);
      const term = mockTerminalInstances[0];
      const btn = screen.getByTestId("term-copy") as HTMLButtonElement;
      term.getSelection.mockReturnValue("cargo build");
      term.clearSelection.mockImplementation(() => {
        term.hasSelection.mockReturnValue(false);
        act(() => term.emitSelectionChange());
      });
      term.hasSelection.mockReturnValue(true);
      act(() => term.emitSelectionChange());
      fireEvent.click(btn);
      await waitFor(() => expect(btn.disabled).toBe(true));

      // xterm emits nothing when a selection covers the same cells as the last one.
      term.hasSelection.mockReturnValue(true);
      fireEvent.mouseUp(document);
      expect(btn.disabled).toBe(false);
      fireEvent.click(btn);
      await waitFor(() => expect(writeText).toHaveBeenCalledTimes(2));
      expect(writeText).toHaveBeenLastCalledWith("cargo build");
    });
  });
  // #869 / story #867: between two postes, one pilot; the others watch.
  describe("shared terminal (#869)", () => {
    function roleFrame(ws: MockWebSocket, frame: Record<string, unknown>) {
      act(() => {
        ws.fireEvent("message", { data: JSON.stringify({ type: "role", ...frame }) });
      });
    }

    function sentResizes(ws: MockWebSocket) {
      return ws.sent
        .filter((s): s is string => typeof s === "string")
        .map((s) => JSON.parse(s))
        .filter((m) => m.type === "resize");
    }

    // A fake area of 1000 × 500 px where a cell is 0.6 × 1.2 font px.
    function areaOf(width: number, height: number) {
      proposeDimensionsImpl.current = () => {
        const font = mockTerminalInstances[0]?.options.fontSize ?? 11;
        return {
          cols: Math.floor(width / (font * 0.6)),
          rows: Math.floor(height / (font * 1.2)),
        };
      };
    }

    async function mountLive() {
      render(<TmuxTerminal session="pdo-run1-impl-iter-1" status="running" />);
      await new Promise((r) => setTimeout(r, 10));
      return { ws: wsInstances[0], term: mockTerminalInstances[0] };
    }

    beforeEach(() => {
      localStorage.clear();
      // The font sizes below are the 100 % ones; the UI scale multiplies them.
      setUiScale(100);
    });
    afterEach(() => {
      setUiScale(DEFAULT_UI_SCALE);
    });

    it("carries the UI scale in its font, drawn out of the app's zoom", async () => {
      setUiScale(120);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "solo" });
      expect(term.options.fontSize).toBeCloseTo(13.2);
      expect(screen.getByTestId("xterm-container").className).toContain("pdo-unzoom");
    });

    it("multiplies its font by the zoom it is given, and lays out again when it changes (CORE-124)", async () => {
      const { rerender } = render(
        <TmuxTerminal session="pdo-hosted-1" status="running" fontScale={1.5} />,
      );
      await new Promise((r) => setTimeout(r, 10));
      const ws = wsInstances[0];
      const term = mockTerminalInstances[0];
      roleFrame(ws, { role: "solo" });
      expect(term.options.fontSize).toBeCloseTo(16.5);
      expect(screen.getByTestId("xterm-container").dataset.fontScale).toBe("1.5");
      rerender(<TmuxTerminal session="pdo-hosted-1" status="running" fontScale={0.5} />);
      expect(term.options.fontSize).toBeCloseTo(5.5);
      expect(mockTerminalInstances).toHaveLength(1);
    });

    it("gives a spectator the zoomed font as its largest, then fits the pilot's grid (CORE-124)", async () => {
      areaOf(1000, 500);
      render(<TmuxTerminal session="pdo-hosted-1" status="running" fontScale={2} />);
      await new Promise((r) => setTimeout(r, 10));
      const ws = wsInstances[0];
      const term = mockTerminalInstances[0];
      roleFrame(ws, { role: "spectator", pilot: { cols: 40, rows: 10 } });
      expect(term.options.fontSize).toBeCloseTo(22);
      roleFrame(ws, { role: "spectator", pilot: { cols: 200, rows: 50 } });
      expect(term.options.fontSize).toBeLessThan(22);
      expect(Math.floor(1000 / (term.options.fontSize * 0.6))).toBeGreaterThanOrEqual(200);
    });

    it("the exported terminal is the core's: zoomed, a spectator that takes control (CORE-124)", async () => {
      areaOf(1000, 500);
      render(<SessionTerminal session="pdo-hosted-1" />);
      await waitFor(() =>
        expect(screen.getByTestId("xterm-container").dataset.fontScale).toBe("1.5"),
      );
      await new Promise((r) => setTimeout(r, 10));
      const ws = wsInstances[0];
      const term = mockTerminalInstances[0];
      expect(ws.url).toContain("/sessions/pdo-hosted-1/pty");
      roleFrame(ws, { role: "solo" });
      expect(term.options.fontSize).toBeCloseTo(16.5);

      roleFrame(ws, { role: "spectator", pilot: { cols: 40, rows: 10 } });
      const container = screen.getByTestId("xterm-container");
      expect(container.dataset.role).toBe("spectator");
      const onData = term.onData.mock.calls[0][0] as (d: string) => void;
      const before = ws.sent.length;
      onData("x");
      expect(ws.sent.length, "a spectator types nothing").toBe(before);
      fireEvent.click(screen.getByTestId("term-take-control"));
      expect(ws.sent.at(-1)).toBe(JSON.stringify({ type: "take_control" }));
      roleFrame(ws, { role: "pilot", spectators: 1 });
      expect(container.dataset.role).toBe("pilot");
      onData("y");
      expect(new TextDecoder().decode(ws.sent.at(-1) as Uint8Array), "the pilot types").toBe("y");
    });

    it("passes the poste in the socket URL, stable across mounts and shared through localStorage", () => {
      const first = render(<TmuxTerminal session="s1" />);
      const url1 = new URL(wsInstances[0].url);
      const poste = url1.searchParams.get("poste");
      expect(poste).toMatch(/^[A-Za-z0-9_-]{8,64}$/);
      expect(url1.pathname).toBe("/sessions/s1/pty");
      first.unmount();

      render(<TmuxTerminal session="s2" />);
      expect(new URL(wsInstances[1].url).searchParams.get("poste")).toBe(poste);
      // Another tab of this browser reads the same key.
      expect(localStorage.getItem("pdo.poste")).toBe(poste);
    });

    it("uses the poste another tab already stored", () => {
      localStorage.setItem("pdo.poste", "tabSharedPoste42");
      render(<TmuxTerminal session="s1" />);
      expect(new URL(wsInstances[0].url).searchParams.get("poste")).toBe("tabSharedPoste42");
    });

    it("solo shows nothing above the terminal and no read-only hint", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "solo" });
      expect(screen.queryByTestId("term-watchers")).toBeNull();
      const container = screen.getByTestId("xterm-container");
      expect(container.parentElement?.dataset.tooltip).toBeUndefined();
      expect(container.dataset.role).toBe("solo");
    });

    it("names the pilot only while another browser watches (CORE-223)", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "solo" });
      expect(screen.getByTestId("term-mode")).toHaveTextContent(/^attached · live$/);
      expect(screen.queryByText("You pilot")).toBeNull();

      roleFrame(ws, { role: "pilot", spectators: 1 });
      const chip = screen.getByTestId("term-mode");
      expect(chip).toHaveAttribute("data-role", "pilot");
      expect(chip).toHaveTextContent("You pilot");
      expect(chip).toHaveTextContent("1 watching");

      roleFrame(ws, { role: "solo" });
      expect(screen.getByTestId("term-mode")).not.toHaveAttribute("data-role");
      expect(screen.getByTestId("term-mode")).toHaveTextContent(/^attached · live$/);
      expect(screen.queryByText("You pilot")).toBeNull();
    });

    it("a pilot with spectators sees an eye and their number", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "pilot", spectators: 1 });
      const eye = screen.getByTestId("term-watchers");
      expect(eye.textContent).toBe("1 watching");
      expect(eye.getAttribute("aria-label")).toBe("Watched from 1 other browser");

      roleFrame(ws, { role: "pilot", spectators: 2 });
      expect(screen.getByTestId("term-watchers").getAttribute("aria-label")).toBe(
        "Watched from 2 other browsers",
      );
      // A pilot keeps typing.
      const term = mockTerminalInstances[0];
      const onData = term.onData.mock.calls[0][0] as (d: string) => void;
      const before = ws.sent.length;
      onData("x");
      expect(ws.sent.length).toBe(before + 1);
    });

    it("a spectator gets the read-only hint, sends no keystrokes and takes the pilot's grid in a smaller font", async () => {
      areaOf(1000, 500);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "spectator", pilot: { cols: 200, rows: 50 } });

      const container = screen.getByTestId("xterm-container");
      expect(container.parentElement?.dataset.tooltip).toBe(
        "Read-only — another browser has control. Take control from the terminal bar.",
      );
      expect(container.dataset.role).toBe("spectator");
      expect(screen.queryByTestId("term-watchers")).toBeNull();

      // Grid = the pilot's, on screen and on its own PTY.
      expect(term.resize).toHaveBeenLastCalledWith(200, 50);
      expect(sentResizes(ws).at(-1)).toEqual({ type: "resize", cols: 200, rows: 50 });

      // Font reduced until the whole grid fits the area.
      const font = term.options.fontSize;
      expect(font).toBeLessThan(11);
      expect(font).toBeGreaterThanOrEqual(6);
      expect(Math.floor(1000 / (font * 0.6))).toBeGreaterThanOrEqual(200);
      expect(Math.floor(500 / (font * 1.2))).toBeGreaterThanOrEqual(50);

      // Keystrokes and binary input never leave the browser.
      const onData = term.onData.mock.calls[0][0] as (d: string) => void;
      const onBinary = term.onBinary.mock.calls[0][0] as (d: string) => void;
      const before = ws.sent.length;
      onData("hello\r");
      onBinary("\x1b[<0;1;1M");
      expect(ws.sent.length).toBe(before);
    });

    it("a spectator follows the pilot's resize", async () => {
      areaOf(1000, 500);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "spectator", pilot: { cols: 120, rows: 30 } });
      roleFrame(ws, { role: "spectator", pilot: { cols: 160, rows: 40 } });
      expect(term.resize).toHaveBeenLastCalledWith(160, 40);
      expect(sentResizes(ws).at(-1)).toEqual({ type: "resize", cols: 160, rows: 40 });
    });

    it("below the font floor, the spectator's area scrolls", async () => {
      areaOf(300, 150);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "spectator", pilot: { cols: 250, rows: 80 } });
      expect(term.options.fontSize).toBe(6);
      expect(screen.getByTestId("xterm-container").className).toContain("overflow-auto");
      expect(term.resize).toHaveBeenLastCalledWith(250, 80);
    });

    it("a spectator whose area is large keeps the normal font", async () => {
      areaOf(3000, 1500);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "spectator", pilot: { cols: 80, rows: 24 } });
      expect(term.options.fontSize).toBe(11);
      expect(term.resize).toHaveBeenLastCalledWith(80, 24);
    });

    it("back to solo: normal font, normal fit, typing again", async () => {
      areaOf(1000, 500);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "spectator", pilot: { cols: 200, rows: 50 } });
      expect(term.options.fontSize).toBeLessThan(11);

      roleFrame(ws, { role: "solo" });
      expect(term.options.fontSize).toBe(11);
      // The fit's own proposal at the normal font, sent to the PTY.
      expect(sentResizes(ws).at(-1)).toEqual({
        type: "resize",
        cols: Math.floor(1000 / (11 * 0.6)),
        rows: Math.floor(500 / (11 * 1.2)),
      });
      expect(screen.getByTestId("xterm-container").className).not.toContain("overflow-auto");
      const onData = term.onData.mock.calls[0][0] as (d: string) => void;
      const before = ws.sent.length;
      onData("x");
      expect(ws.sent.length).toBe(before + 1);
    });

    describe("an area too short for the agent's input box", () => {
      it("gives the agent its fewest rows, and scrolls down to the last ones", async () => {
        areaOf(400, 70); // 5 rows
        const { rerender } = render(<TmuxTerminal session="pdo-run1-impl-iter-1" status="running" minRows={12} />);
        const container = screen.getByTestId("xterm-container");
        Object.defineProperty(container, "scrollHeight", { value: 160 });
        await new Promise((r) => setTimeout(r, 10));
        const ws = wsInstances[0];
        const term = mockTerminalInstances[0];
        // The size sent when the socket opens, and the one of each layout.
        expect(sentResizes(ws).map((m) => m.rows)).toEqual([12]);
        roleFrame(ws, { role: "solo" });
        expect(term.resize).toHaveBeenLastCalledWith(60, 12);
        expect(sentResizes(ws).at(-1)).toEqual({ type: "resize", cols: 60, rows: 12 });
        expect(container.style.overflowY).toBe("auto");
        expect(container.scrollTop).toBe(160);

        // Room again: the plain fit.
        areaOf(400, 264);
        roleFrame(ws, { role: "solo" });
        expect(sentResizes(ws).at(-1)).toEqual({ type: "resize", cols: 60, rows: 20 });
        expect(container.style.overflowY).toBe("");

        // A floor given later lays out again.
        rerender(<TmuxTerminal session="pdo-run1-impl-iter-1" status="running" minRows={30} />);
        expect(sentResizes(ws).at(-1)).toEqual({ type: "resize", cols: 60, rows: 30 });
      });

      it("a terminal with no floor takes what its area shows", async () => {
        areaOf(400, 70);
        const { ws } = await mountLive();
        roleFrame(ws, { role: "solo" });
        expect(sentResizes(ws).at(-1)).toEqual({ type: "resize", cols: 60, rows: 5 });
        expect(screen.getByTestId("xterm-container").style.overflowY).toBe("");
      });
    });

    it("a closed socket drops the role", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "pilot", spectators: 1 });
      expect(screen.getByTestId("term-watchers")).toBeInTheDocument();
      act(() => ws.close());
      expect(screen.queryByTestId("term-watchers")).toBeNull();
    });

    it("a non-role text frame is still written to the terminal", async () => {
      const { ws, term } = await mountLive();
      act(() => ws.fireEvent("message", { data: "plain text" }));
      expect(term.write).toHaveBeenCalledWith("plain text");
    });

    // #870: taking control.
    it("a spectator sees « Watching » and « Take control » in the chip; a click sends the take-control frame", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "solo" });
      expect(screen.queryByTestId("term-take-control")).toBeNull();

      roleFrame(ws, { role: "spectator", pilot: { cols: 120, rows: 30 } });
      const hand = screen.getByTestId("term-take-control");
      expect(hand).toHaveAccessibleName("Take control");
      expect(hand.tagName).toBe("BUTTON");
      expect(screen.getByTestId("term-mode")).toHaveAttribute("data-role", "spectator");
      expect(screen.getByTestId("term-mode")).toHaveTextContent("Watching");
      // Not the one who lost the hand: no take-over notice.
      expect(screen.queryByTestId("term-taken-over")).toBeNull();

      fireEvent.click(hand);
      const frames = ws.sent.filter((s): s is string => typeof s === "string").map((s) => JSON.parse(s));
      expect(frames.at(-1)).toEqual({ type: "take_control" });
    });

    it("a spectator pasting an image gets the import (the window says to take control to send)", async () => {
      const onImportFiles = vi.fn();
      render(
        <TmuxTerminal session="pdo-run1-impl-iter-1" status="running" onImportFiles={onImportFiles} />,
      );
      await new Promise((r) => setTimeout(r, 10));
      roleFrame(wsInstances[0], { role: "spectator", pilot: { cols: 120, rows: 30 } });
      const image = png();
      paste(screen.getByTestId("xterm-container"), [image]);
      expect(onImportFiles).toHaveBeenCalledWith([image]);
    });

    // A reader: `session` × `read` without `attach`.
    const WHY = "You can't attach this session here. Ask an administrator of the test extension.";

    it("a reader watches: Take control greyed with the sentence, no Import nor Detach, no keystroke sent", async () => {
      const onImportFiles = vi.fn();
      render(
        <TmuxTerminal session="pdo-run1-impl-iter-1" status="running" onImportFiles={onImportFiles} />,
      );
      await new Promise((r) => setTimeout(r, 10));
      const ws = wsInstances[0];
      const term = mockTerminalInstances[0];
      expect(screen.getByTestId("term-import")).toBeInTheDocument();
      expect(screen.getByTestId("term-detach")).toBeInTheDocument();

      roleFrame(ws, { role: "spectator", pilot: { cols: 120, rows: 30 }, read_only: WHY });
      const mode = screen.getByTestId("term-mode");
      expect(mode).toHaveAttribute("data-role", "spectator");
      expect(mode).toHaveTextContent("Watching");
      expect(mode).not.toHaveTextContent(/disconnected/i);
      expect(screen.queryByText(/You can't type in this terminal/)).toBeNull();
      const hand = screen.getByTestId("term-take-control");
      expect(hand).toHaveAttribute("aria-disabled", "true");
      expect(hand).toHaveAccessibleName("Take control");
      expect(screen.queryByTestId("term-import")).toBeNull();
      expect(screen.queryByTestId("term-detach")).toBeNull();

      const before = ws.sent.length;
      fireEvent.click(hand);
      requestTakeControl("pdo-run1-impl-iter-1");
      const onData = term.onData.mock.calls[0][0] as (d: string) => void;
      onData("x");
      expect(ws.sent.length, "neither the hand asked nor a key sent").toBe(before);

      // CORE-280: a pasted image is claimed and dropped, nothing typed.
      const pasted = paste(screen.getByTestId("xterm-container"), [png()]);
      expect(pasted.defaultPrevented).toBe(true);
      expect(onImportFiles).not.toHaveBeenCalled();
      expect(ws.sent.length, "a paste sends nothing either").toBe(before);

      // A press on the greyed gesture says why at once.
      fireEvent.pointerDown(hand);
      const tip = await screen.findByRole("tooltip");
      expect(tip).toHaveTextContent("Take control");
      expect(tip).toHaveTextContent(WHY);
    });

    it("a reader alone on the terminal fits its own area and still cannot type", async () => {
      areaOf(1000, 500);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "solo", read_only: WHY });
      expect(screen.getByTestId("term-mode")).toHaveTextContent("Watching");
      expect(screen.getByTestId("term-take-control")).toHaveAttribute("aria-disabled", "true");
      expect(term.options.fontSize).toBe(11);
      expect(sentResizes(ws).at(-1)).toEqual({
        type: "resize",
        cols: Math.floor(1000 / (11 * 0.6)),
        rows: Math.floor(500 / (11 * 1.2)),
      });
      const onData = term.onData.mock.calls[0][0] as (d: string) => void;
      const before = ws.sent.length;
      onData("x");
      expect(ws.sent.length).toBe(before);
    });

    it("a reader's screen says it is read-only, then why", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "solo", read_only: WHY });
      const container = screen.getByTestId("xterm-container");
      expect(container.parentElement?.dataset.tooltip).toBe(
        `Read-only — you can't type in this terminal. ${WHY}`,
      );
    });

    it("the pilot and a solo terminal have no hand", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "pilot", spectators: 1 });
      expect(screen.queryByTestId("term-take-control")).toBeNull();
      roleFrame(ws, { role: "solo" });
      expect(screen.queryByTestId("term-take-control")).toBeNull();
    });

    it("the new pilot goes back to its normal fit and types again", async () => {
      areaOf(1000, 500);
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "spectator", pilot: { cols: 200, rows: 50 } });
      fireEvent.click(screen.getByTestId("term-take-control"));
      roleFrame(ws, { role: "pilot", spectators: 1 });

      expect(term.options.fontSize).toBe(11);
      expect(sentResizes(ws).at(-1)).toEqual({
        type: "resize",
        cols: Math.floor(1000 / (11 * 0.6)),
        rows: Math.floor(500 / (11 * 1.2)),
      });
      expect(screen.queryByTestId("term-take-control")).toBeNull();
      expect(screen.getByTestId("term-watchers").textContent).toBe("1 watching");
      const onData = term.onData.mock.calls[0][0] as (d: string) => void;
      const before = ws.sent.length;
      onData("x");
      expect(ws.sent.length).toBe(before + 1);
    });

    it("pilot → spectator: « Another browser took control » for a few seconds, then the hand stays", async () => {
      const { ws, term } = await mountLive();
      roleFrame(ws, { role: "pilot", spectators: 1 });
      vi.useFakeTimers();
      try {
        roleFrame(ws, { role: "spectator", pilot: { cols: 90, rows: 30 } });
        expect(screen.getByTestId("term-taken-over").textContent).toBe(
          "Another browser took control",
        );
        expect(screen.getByTestId("term-take-control")).toBeInTheDocument();
        // Read-only from now on.
        const onData = term.onData.mock.calls[0][0] as (d: string) => void;
        const before = ws.sent.length;
        onData("x");
        expect(ws.sent.length).toBe(before);

        act(() => {
          vi.advanceTimersByTime(4100);
        });
        expect(screen.queryByTestId("term-taken-over")).toBeNull();
        expect(screen.getByTestId("term-take-control")).toBeInTheDocument();
      } finally {
        vi.useRealTimers();
      }
    });

    it("the take-over notice goes away when the hand comes back", async () => {
      const { ws } = await mountLive();
      roleFrame(ws, { role: "pilot", spectators: 1 });
      roleFrame(ws, { role: "spectator", pilot: { cols: 90, rows: 30 } });
      expect(screen.getByTestId("term-taken-over")).toBeInTheDocument();
      roleFrame(ws, { role: "pilot", spectators: 1 });
      expect(screen.queryByTestId("term-taken-over")).toBeNull();
    });

    it("tells the parent whether this browser spectates", async () => {
      const onSpectatingChange = vi.fn();
      render(
        <TmuxTerminal
          session="pdo-run1-impl-iter-1"
          status="running"
          onSpectatingChange={onSpectatingChange}
        />,
      );
      await new Promise((r) => setTimeout(r, 10));
      const ws = wsInstances[0];
      expect(onSpectatingChange).toHaveBeenLastCalledWith(false);
      roleFrame(ws, { role: "spectator", pilot: { cols: 90, rows: 30 } });
      expect(onSpectatingChange).toHaveBeenLastCalledWith(true);
      roleFrame(ws, { role: "pilot", spectators: 1 });
      expect(onSpectatingChange).toHaveBeenLastCalledWith(false);
    });

    it("two terminals hold their roles independently", async () => {
      render(
        <>
          <TmuxTerminal session="term-one" status="running" />
          <TmuxTerminal session="term-two" status="running" />
        </>,
      );
      await new Promise((r) => setTimeout(r, 10));
      const [one, two] = wsInstances;
      roleFrame(one, { role: "spectator", pilot: { cols: 90, rows: 30 } });
      roleFrame(two, { role: "pilot", spectators: 1 });
      const hands = screen.getAllByTestId("term-take-control");
      expect(hands).toHaveLength(1);
      fireEvent.click(hands[0]);
      const sentTake = (ws: MockWebSocket) =>
        ws.sent.filter((s) => s === JSON.stringify({ type: "take_control" })).length;
      expect(sentTake(one)).toBe(1);
      expect(sentTake(two)).toBe(0);
    });

    it("a frozen pane opens no socket and has no role", async () => {
      fetchPaneMock.mockResolvedValue({
        content: "❯ ",
        session_name: "pdo-run-1-cop-iter-1",
        resumed: false,
        stale: false,
        source: "snapshot",
      });
      render(
        <TmuxTerminal
          session="pdo-run-1-cop-iter-1"
          status="completed"
          paneSource={{ runId: "run-1", nodeId: "cop", iter: 1 }}
        />,
      );
      await new Promise((r) => setTimeout(r, 10));
      expect(wsInstances).toHaveLength(0);
      const container = screen.getByTestId("xterm-container");
      expect(container.dataset.role).toBeUndefined();
      expect(container.parentElement?.dataset.tooltip).toBeUndefined();
      expect(screen.queryByTestId("term-watchers")).toBeNull();
    });
  });

  describe("file import", () => {
    const fileDrop = (files: File[]) => ({
      dataTransfer: {
        files,
        items: files.map(() => ({ kind: "file" })),
        types: ["Files"],
        dropEffect: "none",
      },
    });

    it("a PDF dropped on the terminal is handed to the import, pre-filled", () => {
      const onImportFiles = vi.fn();
      render(<TmuxTerminal session="s-import" status="running" onImportFiles={onImportFiles} />);
      const root = screen.getByTestId("tmux-terminal");
      const pdf = new File(["%PDF"], "contrat.pdf", { type: "application/pdf" });
      fireEvent.dragEnter(root, fileDrop([pdf]));
      expect(screen.getByTestId("skill-drop-overlay")).toHaveTextContent(
        "Drop to import 1 file into this node",
      );
      fireEvent.drop(root, fileDrop([pdf]));
      expect(onImportFiles).toHaveBeenCalledWith([pdf]);
      expect(screen.queryByTestId("skill-drop-overlay")).toBeNull();
    });

    it("the Import button sits in the toolbar and opens the import with no file", () => {
      const onImportFiles = vi.fn();
      render(<TmuxTerminal session="s-import" status="running" onImportFiles={onImportFiles} />);
      const button = screen.getByTestId("term-import");
      expect(button).toHaveAccessibleName("Import files into this node");
      fireEvent.click(button);
      expect(onImportFiles).toHaveBeenCalledWith([]);
    });

    it("without a live session the Import button is off and says why", () => {
      const onImportFiles = vi.fn();
      render(
        <TmuxTerminal
          session="s-import"
          status="running"
          onImportFiles={onImportFiles}
          importDisabledReason="This node has no live session"
        />,
      );
      const button = screen.getByTestId("term-import");
      expect(button).toHaveAccessibleName("This node has no live session");
      expect(button).toHaveAttribute("aria-disabled", "true");
      fireEvent.click(button);
      expect(onImportFiles).not.toHaveBeenCalled();
    });

    // CORE-280: Ctrl+V (Cmd+V) hands the browser's paste to the terminal.
    it("an image pasted on the terminal opens the import with it, and nothing reaches xterm", () => {
      const onImportFiles = vi.fn();
      render(<TmuxTerminal session="s-import" status="running" onImportFiles={onImportFiles} />);
      const image = png();
      const xtermListener = vi.fn();
      const container = screen.getByTestId("xterm-container");
      container.addEventListener("paste", xtermListener);
      const event = paste(container, [image]);
      expect(onImportFiles).toHaveBeenCalledTimes(1);
      expect(onImportFiles).toHaveBeenCalledWith([image]);
      expect(event.defaultPrevented).toBe(true);
      expect(xtermListener).not.toHaveBeenCalled();
    });

    it("a text paste is left to xterm, as before", () => {
      const onImportFiles = vi.fn();
      render(<TmuxTerminal session="s-import" status="running" onImportFiles={onImportFiles} />);
      const xtermListener = vi.fn();
      const container = screen.getByTestId("xterm-container");
      container.addEventListener("paste", xtermListener);
      const event = paste(container, [], "ls -la");
      expect(onImportFiles).not.toHaveBeenCalled();
      expect(event.defaultPrevented).toBe(false);
      expect(xtermListener).toHaveBeenCalledTimes(1);
    });

    it("an image pasted outside the screen (the toolbar) is left alone", () => {
      const onImportFiles = vi.fn();
      render(<TmuxTerminal session="s-import" status="running" onImportFiles={onImportFiles} />);
      const event = paste(screen.getByTestId("term-import"), [png()]);
      expect(onImportFiles).not.toHaveBeenCalled();
      expect(event.defaultPrevented).toBe(false);
    });

    it("no import handler: a pasted image is left alone (the Run shell)", () => {
      render(<TmuxTerminal session="s-shell" status="running" />);
      const event = paste(screen.getByTestId("xterm-container"), [png()]);
      expect(event.defaultPrevented).toBe(false);
    });

    it("no import handler, no Import button and no drop target (the Run shell)", () => {
      render(<TmuxTerminal session="s-shell" status="running" />);
      expect(screen.queryByTestId("term-import")).toBeNull();
      fireEvent.dragEnter(screen.getByTestId("tmux-terminal"), fileDrop([new File(["x"], "a.txt")]));
      expect(screen.queryByTestId("skill-drop-overlay")).toBeNull();
    });
  });
});

describe("a terminal refused at its opening", () => {
  const SENTENCE = "You can't pilot this test/note here.";
  const refusal = () =>
    new ApiError(SENTENCE, {
      status: 403,
      body: { error: "operation_refused", reason: "pilot", sentence: SENTENCE },
    });
  /** The daemon refuses the PTY upgrade: the socket ends before it opened. */
  const refuseUpgrade = () => {
    const ws = wsInstances[wsInstances.length - 1];
    ws.listeners.open = [];
    act(() => ws.close());
  };

  beforeEach(() => {
    wsInstances.length = 0;
    fetchPtyAccessMock.mockReset();
    fetchPtyAccessMock.mockResolvedValue({ access: "drives" });
    vi.mocked(attachSession).mockReset();
    resetToasts();
  });

  it("says the Phrase de refus over the empty terminal, and offers neither the window nor the import", async () => {
    fetchPtyAccessMock.mockRejectedValue(refusal());
    render(<TmuxTerminal session="pdo-hosted-g1" onImportFiles={() => {}} />);
    refuseUpgrade();

    expect(await screen.findByTestId("term-refusal")).toHaveTextContent(SENTENCE);
    expect(fetchPtyAccessMock).toHaveBeenCalledWith("pdo-hosted-g1");
    expect(screen.queryByTestId("term-detach")).toBeNull();
    expect(screen.queryByTestId("term-veil")).toBeNull();
  });

  it("says a concealed terminal is not available, without naming why", async () => {
    fetchPtyAccessMock.mockRejectedValue(new ApiError("not found", { status: 404 }));
    render(<TmuxTerminal session="pdo-hosted-g1" />);
    refuseUpgrade();

    expect(await screen.findByTestId("term-refusal")).toHaveTextContent(
      "This terminal is not available to you.",
    );
  });

  it("says nothing when the daemon could not be asked: an unreachable daemon refuses nothing", async () => {
    fetchPtyAccessMock.mockRejectedValue(new TypeError("Failed to fetch"));
    render(<TmuxTerminal session="pdo-hosted-g1" />);
    refuseUpgrade();

    await waitFor(() => expect(fetchPtyAccessMock).toHaveBeenCalled());
    expect(screen.queryByTestId("term-refusal")).toBeNull();
  });

  it("asks nothing of a terminal that opened", async () => {
    render(<TmuxTerminal session="pdo-hosted-g1" />);
    await waitFor(() => expect(screen.getByTestId("term-toolbar")).toBeInTheDocument());
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 10));
    });
    expect(fetchPtyAccessMock).not.toHaveBeenCalled();
    expect(screen.queryByTestId("term-refusal")).toBeNull();
  });

  it("keeps the refusal of the session shown when the answer about the previous one comes late", async () => {
    let answerA: (value: unknown) => void = () => {};
    fetchPtyAccessMock.mockImplementationOnce(() => new Promise((resolve) => (answerA = resolve)));
    const { rerender } = render(<TmuxTerminal session="pdo-hosted-a" />);
    refuseUpgrade();
    fetchPtyAccessMock.mockRejectedValueOnce(refusal());
    rerender(<TmuxTerminal session="pdo-hosted-b" />);
    refuseUpgrade();
    expect(await screen.findByTestId("term-refusal")).toHaveTextContent(SENTENCE);

    await act(async () => answerA({ access: "drives" }));
    expect(screen.getByTestId("term-refusal")).toHaveTextContent(SENTENCE);
  });

  it("says why when the terminal is refused at its reopening, after it was open", async () => {
    vi.useFakeTimers();
    try {
      fetchPtyAccessMock.mockRejectedValue(refusal());
      render(<TmuxTerminal session="pdo-hosted-g1" />);
      act(() => {
        vi.advanceTimersByTime(10);
      });
      act(() => wsInstances[0].close());
      act(() => {
        vi.advanceTimersByTime(2_000);
      });
      expect(fetchPtyAccessMock).not.toHaveBeenCalled();
      fireEvent.click(screen.getByTestId("term-reconnect"));
      refuseUpgrade();
      await act(async () => {
        await vi.advanceTimersByTimeAsync(0);
      });
      expect(screen.getByTestId("term-refusal")).toHaveTextContent(SENTENCE);
      expect(screen.queryByTestId("term-veil")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("says why the window did not open when the daemon refuses it", async () => {
    vi.mocked(attachSession).mockRejectedValue(refusal());
    render(<TmuxTerminal session="pdo-hosted-g1" />);

    fireEvent.click(screen.getByTestId("term-detach"));

    await waitFor(() =>
      expect(useToasts.getState().toasts).toEqual([
        expect.objectContaining({ message: SENTENCE, kind: "error" }),
      ]),
    );
  });
});
