/**
 * CORE-124 — the session terminal `@pdo/extension-ui` exports, and the control
 * of the Zoom du terminal: the zoom of the session, live on every Poste, times
 * the zoom the host imposes; the role and the gestures are the core's terminal.
 */
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { WsMessage } from "../../run/model/liveStream";

const { subscribers, terminalProps, mounts, fetchZoom, putZoom, fetchHosted, fetchByKey } = vi.hoisted(() => ({
  subscribers: [] as ((msg: WsMessage) => void)[],
  terminalProps: [] as Record<string, unknown>[],
  mounts: { count: 0 },
  fetchZoom: vi.fn(),
  putZoom: vi.fn(),
  fetchHosted: vi.fn(),
  fetchByKey: vi.fn(),
}));

vi.mock("../../run/store/useDaemonSocket", () => {
  // As the stream's: a listener subscribed twice is one, gone at the first leave.
  const subscribe = (listener: (msg: WsMessage) => void) => {
    if (!subscribers.includes(listener)) subscribers.push(listener);
    return () => {
      const at = subscribers.indexOf(listener);
      if (at >= 0) subscribers.splice(at, 1);
    };
  };
  return { subscribe, useDaemonSocket: () => ({ status: "connected", subscribe }) };
});

vi.mock("../api/sessions", () => ({
  fetchTerminalZoom: (session: string) => fetchZoom(session),
  putTerminalZoom: (session: string, zoom: number) => putZoom(session, zoom),
}));

vi.mock("../api/hostedSessions", () => ({
  fetchHostedSession: (session: string) => fetchHosted(session),
  fetchHostedSessionByKey: (extension: string, key: string) => fetchByKey(extension, key),
}));

// The core's terminal, as the extensions get it: what it is handed.
vi.mock("./TmuxTerminal", async () => {
  const { useEffect } = await import("react");
  function CoreTerminal(props: Record<string, unknown>) {
    terminalProps.push(props);
    useEffect(() => {
      mounts.count += 1;
    }, []);
    return <div data-testid="core-terminal" data-font-scale={String(props.fontScale)} />;
  }
  return { default: CoreTerminal };
});

const toasts = vi.hoisted(() => [] as unknown[][]);
vi.mock("../../shared/ui/kit", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/ui/kit")>()),
  toast: (...args: unknown[]) => toasts.push(args),
}));

import SessionTerminal from "./SessionTerminal";
import TerminalZoom, { NOT_HOSTED_HINT } from "./TerminalZoom";
import { extensionUiModule } from "../../shared/extensions/uiModule";
import { ApiError } from "../../shared/http/client";

const HOSTED = "pdo-hosted-1a2b3c";

function emit(msg: WsMessage) {
  act(() => [...subscribers].forEach((listener) => listener(msg)));
}

/** What the core's terminal is told it waits for before it connects. */
function unattached() {
  return terminalProps.at(-1)!.unattached;
}

function fontScale() {
  return Number(screen.getByTestId("core-terminal").dataset.fontScale);
}

beforeEach(() => {
  subscribers.length = 0;
  terminalProps.length = 0;
  toasts.length = 0;
  fetchZoom.mockReset();
  putZoom.mockReset();
  fetchHosted.mockReset();
  fetchHosted.mockImplementation(async (id: string) => ({ id, state: "running" }));
  fetchByKey.mockReset();
  fetchByKey.mockRejectedValue(new ApiError("no hosted session", { status: 404 }));
  fetchZoom.mockImplementation(async (session: string) =>
    session.startsWith("pdo-hosted-") ? { zoom: 125, hosted: true } : { zoom: 100, hosted: false },
  );
  putZoom.mockImplementation(async (_session: string, zoom: number) => ({ zoom, hosted: true }));
});

afterEach(() => vi.useRealTimers());

describe("the exported session terminal", () => {
  it("is what @pdo/extension-ui hands out, with the zoom control and its hook", () => {
    expect(extensionUiModule.SessionTerminal).toBe(SessionTerminal);
    expect(extensionUiModule.TerminalZoom).toBe(TerminalZoom);
    expect(typeof extensionUiModule.useTerminalZoom).toBe("function");
  });

  it("is the core's terminal for any session by its id, its gestures passed through", async () => {
    const onSpectatingChange = vi.fn();
    render(<SessionTerminal session="pdo-run1-impl-iter-1" onSpectatingChange={onSpectatingChange} />);
    await waitFor(() => expect(fetchZoom).toHaveBeenCalledWith("pdo-run1-impl-iter-1"));
    const props = terminalProps.at(-1)!;
    expect(props.session).toBe("pdo-run1-impl-iter-1");
    expect(props.onSpectatingChange).toBe(onSpectatingChange);
    // No node identity: the live attach only, no post-mortem pane.
    expect(props.paneSource).toBeUndefined();
    expect(fontScale()).toBe(1);
  });

  it("scales its text by the session's Zoom du terminal, and follows it live", async () => {
    render(<SessionTerminal session={HOSTED} />);
    await waitFor(() => expect(fontScale()).toBe(1.25));

    // Set from another Poste, the Host or the API: every terminal follows.
    emit({ type: "hosted_session_changed", session: { id: HOSTED, terminal_zoom: 150 } });
    expect(fontScale()).toBe(1.5);
    // Another session's change is not this one's.
    emit({ type: "hosted_session_changed", session: { id: "pdo-hosted-other", terminal_zoom: 50 } });
    expect(fontScale()).toBe(1.5);
  });

  describe("of a session of an earlier version, relaunched as a Run", () => {
    // Each test has its own: a page follows one for its whole life.
    function relaunched(name: string) {
      const old = { id: `pdo-hosted-${name}`, extension: "test", key: name, state: "ended" } as const;
      const run = { ...old, id: `pdo-${name}-__session__-iter-1`, run_id: name, state: "running", terminal_zoom: 150 } as const;
      fetchHosted.mockImplementation(async (id: string) => (id === old.id ? old : run));
      fetchZoom.mockImplementation(async (id: string) => ({ zoom: id === old.id ? 125 : 150, hosted: true }));
      return { old, run };
    }
    const shows = (id: string) =>
      waitFor(() => expect(terminalProps.at(-1)).toMatchObject({ session: id, unattached: undefined }));

    it("goes on with it", async () => {
      const { old, run } = relaunched("t1");
      render(<SessionTerminal session={old.id} />);
      await shows(old.id);
      emit({ type: "hosted_session_changed", session: run });
      await shows(run.id);
      await waitFor(() => expect(fontScale()).toBe(1.5));
    });

    // Full screen: the detail leaves, the terminal alone goes on.
    it("goes on with it once another brick of the page is gone", async () => {
      const { old, run } = relaunched("t2");
      const page = (detail: boolean) => (
        <>
          {detail && <TerminalZoom session={old.id} />}
          <SessionTerminal session={old.id} />
        </>
      );
      const { rerender } = render(page(true));
      await shows(old.id);
      rerender(page(false));
      emit({ type: "hosted_session_changed", session: run });
      await shows(run.id);
    });

    it("goes on with it after a resync, when its relaunch was missed", async () => {
      const { old, run } = relaunched("t3");
      render(<SessionTerminal session={old.id} />);
      await shows(old.id);
      fetchByKey.mockResolvedValue(run);
      emit({ type: "resync" });
      await shows(run.id);
      expect(fetchByKey).toHaveBeenCalledWith("test", "t3");
    });
  });

  it("combines the zoom the host imposes with the session's", async () => {
    const { rerender } = render(<SessionTerminal session={HOSTED} zoom={0.5} />);
    await waitFor(() => expect(fontScale()).toBe(0.625));
    rerender(<SessionTerminal session={HOSTED} zoom={2} />);
    expect(fontScale()).toBe(2.5);
    // A zoom that is no positive factor counts as none.
    rerender(<SessionTerminal session={HOSTED} zoom={0} />);
    expect(fontScale()).toBe(1.25);
  });

  it("reads the zoom again after a resync of the stream", async () => {
    render(<SessionTerminal session={HOSTED} />);
    await waitFor(() => expect(fontScale()).toBe(1.25));
    fetchZoom.mockResolvedValue({ zoom: 200, hosted: true });
    emit({ type: "resync" });
    await waitFor(() => expect(fontScale()).toBe(2));
  });

  it("connects anew to a Session hébergée relaunched after it ended", async () => {
    mounts.count = 0;
    render(<SessionTerminal session={HOSTED} />);
    await waitFor(() => expect(fontScale()).toBe(1.25));
    expect(mounts.count).toBe(1);
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "running" } });
    expect(mounts.count).toBe(1);
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "ended" } });
    expect(mounts.count).toBe(1);
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "starting" } });
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "running" } });
    expect(mounts.count).toBe(2);
    // Running on: nothing more.
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "awaiting_user" } });
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "running" } });
    expect(mounts.count).toBe(2);
  });

  it("connects anew after a relaunch it did not see end (opened on an ended session)", async () => {
    mounts.count = 0;
    render(<SessionTerminal session={HOSTED} />);
    await waitFor(() => expect(fontScale()).toBe(1.25));
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "starting" } });
    expect(mounts.count, "not before its process is up").toBe(1);
    emit({ type: "hosted_session_changed", session: { id: HOSTED, state: "running" } });
    expect(mounts.count).toBe(2);
  });

  describe("a session that is not up yet (CORE-744)", () => {
    const at = (state: string) => ({ id: HOSTED, state });
    const changed = (state: string) =>
      emit({ type: "hosted_session_changed", session: { id: HOSTED, state } } as WsMessage);

    it("connects to one opened while it was starting only once it runs", async () => {
      fetchHosted.mockResolvedValue(at("starting"));
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(unattached()).toBe("starting"));
      changed("starting");
      expect(unattached()).toBe("starting");
      changed("running");
      expect(unattached()).toBeUndefined();
    });

    it("connects to one whose agent asks at once: its running was not seen", async () => {
      fetchHosted.mockResolvedValue(at("starting"));
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(unattached()).toBe("starting"));
      changed("awaiting_user");
      expect(unattached()).toBeUndefined();
    });

    it("connects to nothing before it knows, and to a session that runs at once", async () => {
      let answer: (session: unknown) => void = () => {};
      fetchHosted.mockReturnValue(new Promise((resolve) => (answer = resolve)));
      mounts.count = 0;
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(fontScale()).toBe(1.25));
      expect(unattached()).toBe("probing");
      await act(async () => answer(at("running")));
      expect(unattached()).toBeUndefined();
      expect(mounts.count).toBe(1);
    });

    it("does not go back to starting on an answer older than what it heard", async () => {
      let answer: (session: unknown) => void = () => {};
      fetchHosted.mockReturnValue(new Promise((resolve) => (answer = resolve)));
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(fontScale()).toBe(1.25));
      changed("running");
      await act(async () => answer(at("starting")));
      expect(unattached()).toBeUndefined();
    });

    it("reads it again after a resync, which replays nothing", async () => {
      fetchHosted.mockResolvedValue(at("starting"));
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(unattached()).toBe("starting"));
      fetchHosted.mockResolvedValue(at("running"));
      emit({ type: "resync" });
      await waitFor(() => expect(unattached()).toBeUndefined());
    });

    it("waits again while a relaunch waits", async () => {
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(unattached()).toBeUndefined());
      changed("ended");
      expect(unattached(), "its last screen stays").toBeUndefined();
      changed("starting");
      expect(unattached()).toBe("starting");
    });

    it("connects to one set aside only once its resume is done, its state unchanged meanwhile", async () => {
      const aside = (phase: string) => ({ id: HOSTED, state: "awaiting_user", set_aside: { since: "t", phase } });
      fetchHosted.mockResolvedValue(aside("resuming"));
      mounts.count = 0;
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(unattached()).toBe("set_aside"));
      emit({ type: "hosted_session_changed", session: aside("resuming") } as WsMessage);
      expect(unattached()).toBe("set_aside");
      expect(mounts.count).toBe(1);
      changed("running");
      expect(unattached()).toBeUndefined();
      expect(mounts.count, "it connects anew").toBe(2);
    });

    it("lets go of a session set aside while it shows it, and connects anew when it is back", async () => {
      mounts.count = 0;
      render(<SessionTerminal session={HOSTED} />);
      await waitFor(() => expect(unattached()).toBeUndefined());
      const aside = { id: HOSTED, state: "awaiting_user", set_aside: { since: "t", phase: "set_aside" } };
      emit({ type: "hosted_session_changed", session: aside } as WsMessage);
      expect(unattached()).toBe("set_aside");
      // It waits for a person again at once: its running was not seen.
      changed("awaiting_user");
      expect(unattached()).toBeUndefined();
      expect(mounts.count).toBe(2);
    });

    it("connects at once to a session whose state it cannot read", async () => {
      fetchHosted.mockRejectedValue(new ApiError("no such session", { status: 404 }));
      render(<SessionTerminal session="pdo-run1-impl-iter-1" />);
      await waitFor(() => expect(screen.getByTestId("core-terminal")).toBeInTheDocument());
      await waitFor(() => expect(unattached()).toBeUndefined());
    });
  });

  it("keeps 100 % when the zoom cannot be read", async () => {
    fetchZoom.mockRejectedValue(new Error("refused"));
    render(<SessionTerminal session={HOSTED} zoom={1.5} />);
    await waitFor(() => expect(fetchZoom).toHaveBeenCalled());
    expect(fontScale()).toBe(1.5);
  });
});

describe("the Zoom du terminal control", () => {
  function step(label: string) {
    return screen.getByRole("radio", { name: label });
  }

  it("offers 50 to 200 %, says it is the same for everyone watching, and sets it", async () => {
    render(<TerminalZoom session={HOSTED} />);
    await waitFor(() => expect(step("125%").getAttribute("aria-checked")).toBe("true"));
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual([
      "50%",
      "75%",
      "100%",
      "125%",
      "150%",
      "200%",
    ]);
    expect(screen.getByText("same for everyone watching")).toBeInTheDocument();

    fireEvent.click(step("150%"));
    expect(putZoom).toHaveBeenCalledWith(HOSTED, 150);
    await waitFor(() => expect(step("150%").getAttribute("aria-checked")).toBe("true"));

    fireEvent.click(screen.getByTestId("terminal-zoom-in"));
    expect(putZoom).toHaveBeenLastCalledWith(HOSTED, 200);
    await waitFor(() => expect(screen.getByTestId("terminal-zoom").dataset.zoom).toBe("200"));
    expect(screen.getByTestId("terminal-zoom-in")).toBeDisabled();

    fireEvent.click(screen.getByTestId("terminal-zoom-out"));
    expect(putZoom).toHaveBeenLastCalledWith(HOSTED, 150);
  });

  it("follows a change made elsewhere", async () => {
    render(<TerminalZoom session={HOSTED} />);
    await waitFor(() => expect(step("125%").getAttribute("aria-checked")).toBe("true"));
    emit({ type: "hosted_session_changed", session: { id: HOSTED, terminal_zoom: 50 } });
    expect(step("50%").getAttribute("aria-checked")).toBe("true");
    expect(screen.getByTestId("terminal-zoom-out")).toBeDisabled();
  });

  it("goes back to the session's zoom and says why when the change is refused", async () => {
    putZoom.mockRejectedValue(new Error("Refused: session zoom"));
    render(<TerminalZoom session={HOSTED} />);
    await waitFor(() => expect(step("125%").getAttribute("aria-checked")).toBe("true"));
    fireEvent.click(step("200%"));
    await waitFor(() => expect(toasts).toHaveLength(1));
    expect(toasts[0]).toEqual(["Refused: session zoom", "error", { title: "Terminal zoom" }]);
    expect(step("125%").getAttribute("aria-checked")).toBe("true");
  });

  it("shows a zoom set between two steps as a segment of its own", async () => {
    fetchZoom.mockResolvedValue({ zoom: 110, hosted: true });
    render(<TerminalZoom session={HOSTED} />);
    await waitFor(() => expect(step("110%").getAttribute("aria-checked")).toBe("true"));
    expect(step("110%").tabIndex).toBe(0);
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual([
      "50%",
      "75%",
      "100%",
      "110%",
      "125%",
      "150%",
      "200%",
    ]);
    fireEvent.click(screen.getByTestId("terminal-zoom-in"));
    expect(putZoom).toHaveBeenLastCalledWith(HOSTED, 125);
  });

  it("is off for whom may not read the session, and unknown while the daemon is away", async () => {
    fetchZoom.mockRejectedValueOnce(new ApiError("Refused", { status: 403 }));
    const { unmount } = render(<TerminalZoom session={HOSTED} />);
    await waitFor(() => expect(screen.getByTestId("terminal-zoom").title).toBe(NOT_HOSTED_HINT));
    expect(step("100%")).toBeDisabled();
    unmount();

    fetchZoom.mockRejectedValueOnce(new ApiError("Failed to fetch"));
    render(<TerminalZoom session={HOSTED} />);
    await waitFor(() => expect(fetchZoom).toHaveBeenCalledTimes(2));
    expect(screen.getByTestId("terminal-zoom").title).toBe("");
    expect(step("100%")).toBeDisabled();
    // Back, the stream resyncs: the session's zoom, settable.
    emit({ type: "resync" });
    await waitFor(() => expect(step("125%").getAttribute("aria-checked")).toBe("true"));
    expect(step("150%")).not.toBeDisabled();
  });

  it("is off for a session that carries no zoom", async () => {
    render(<TerminalZoom session="pdo-run1-impl-iter-1" />);
    await waitFor(() => expect(screen.getByTestId("terminal-zoom").title).toBe(NOT_HOSTED_HINT));
    expect(step("100%")).toBeDisabled();
    expect(screen.getByTestId("terminal-zoom-in")).toBeDisabled();
    fireEvent.click(step("150%"));
    expect(putZoom).not.toHaveBeenCalled();
  });
});
