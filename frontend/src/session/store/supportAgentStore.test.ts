import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../../shared/http/client";
import { asideSupportAgent, liveSupportAgent as live, noSupportAgent as closed, preparingSupportAgent } from "../../test/fixtures/supportStatus";

const api = vi.hoisted(() => ({
  fetchSupportAgent: vi.fn(),
  openSupportAgent: vi.fn(),
  askSupportAgent: vi.fn(),
  closeSupportAgent: vi.fn(),
  keepSupportAgent: vi.fn(),
  checkSupportAgent: vi.fn(),
  resumeSupportAgent: vi.fn(),
}));
vi.mock("../api/support", () => api);
const toast = vi.hoisted(() => vi.fn());
vi.mock("../../shared/ui/kit", async (importOriginal) => ({ ...(await importOriginal<object>()), toast }));

import { SEEN_GRACE_MS, useSupportAgent, whereIs } from "./supportAgentStore";
import { hasNewAnswer } from "../model/supportAgent";

const SHOWN = { agent: { harness: "claude", model: "opus" }, runner: null };
const DEFAULT = { mode: "profile", profile_id: "default" } as const;

beforeEach(() => {
  vi.clearAllMocks();
  vi.useRealTimers();
  localStorage.clear();
  useSupportAgent.setState({
    status: null,
    dialog: null,
    opening: null,
    asking: [],
    expanded: false,
    pending: false,
    stillThere: null,
    seenAnswer: null,
    collapsedAt: 0,
  });
});

const unread = () => {
  const s = useSupportAgent.getState();
  return !s.expanded && hasNewAnswer(s.status, s.seenAnswer);
};

describe("support agent store", () => {
  it("opens, shows the terminal and closes the window", async () => {
    api.openSupportAgent.mockResolvedValue(live);
    useSupportAgent.getState().showDialog("why?");
    const opened = await useSupportAgent.getState().open(DEFAULT, "why?", false, SHOWN);
    expect(opened).toBe(true);
    expect(api.openSupportAgent).toHaveBeenCalledWith({ mode: "profile", profile_id: "default" }, "why?", false);
    expect(useSupportAgent.getState()).toMatchObject({ status: live, dialog: null, expanded: true });
  });

  it("says a refused gesture and keeps the window", async () => {
    api.openSupportAgent.mockRejectedValue(new Error("the harness `pi` is not installed on this machine"));
    useSupportAgent.getState().showDialog("why?");
    expect(await useSupportAgent.getState().open({ mode: "custom", harness: "pi" }, "why?", true, SHOWN)).toBe(false);
    expect(toast).toHaveBeenCalledWith("the harness `pi` is not installed on this machine", "error");
    expect(useSupportAgent.getState().dialog).toEqual({ question: "why?", choice: { mode: "custom", harness: "pi" } });
    expect(useSupportAgent.getState()).toMatchObject({ opening: null, expanded: false });
  });

  it("leaves a refusal of its Runner to the window, without a toast", async () => {
    api.openSupportAgent.mockRejectedValue(new ApiError("no Runner", { status: 409, body: { refusal: { code: "no_runner" } } }));
    expect(await useSupportAgent.getState().open(DEFAULT, "why?", false, SHOWN)).toBe(false);
    expect(toast).not.toHaveBeenCalled();
    expect(useSupportAgent.getState().dialog).toEqual({ question: "why?", choice: DEFAULT });
  });

  /** An opening the daemon has not answered yet. */
  function inFlight() {
    let answer: (status: typeof live) => void = () => {};
    api.openSupportAgent.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const opened = useSupportAgent.getState().open(DEFAULT, " why? ", true, { ...SHOWN, runner: "aws-1" });
    return { opened, answer: (status: typeof live) => answer(status) };
  }

  it("shows the agent at the click, and the one it replaces does not hide it", async () => {
    useSupportAgent.setState({ status: live });
    api.fetchSupportAgent.mockResolvedValue(closed);
    const { opened, answer } = inFlight();
    expect(useSupportAgent.getState()).toMatchObject({
      dialog: null,
      expanded: true,
      opening: { agent: SHOWN.agent, runner: "aws-1", question: "why?" },
    });
    expect(whereIs(useSupportAgent.getState())).toBe("opening");
    useSupportAgent.getState().changed(live.session, { change: "closed", idle: false });
    await vi.waitFor(() => expect(useSupportAgent.getState().status).toEqual(closed));
    expect(useSupportAgent.getState().expanded).toBe(true);
    answer(preparingSupportAgent);
    expect(await opened).toBe(true);
    expect(useSupportAgent.getState()).toMatchObject({ opening: null, expanded: true });
    expect(whereIs(useSupportAgent.getState())).toBe("preparing");
  });

  it("stays minimized when it was while it opened, and its first answer lights the dot", async () => {
    const { opened, answer } = inFlight();
    useSupportAgent.getState().collapse();
    answer(preparingSupportAgent);
    await opened;
    expect(useSupportAgent.getState().expanded).toBe(false);
    expect(unread()).toBe(false);
    useSupportAgent.getState().changed(live.session, { change: "answered", last_output_at: "2027-01-15T08:00:07.000Z" });
    api.fetchSupportAgent.mockResolvedValue({ ...live, last_output_at: "2027-01-15T08:00:07.000Z" });
    await useSupportAgent.getState().refresh();
    expect(unread()).toBe(true);
  });

  it("ended while it opened, it is closed as soon as it is open", async () => {
    api.closeSupportAgent.mockResolvedValue(closed);
    const { opened, answer } = inFlight();
    await useSupportAgent.getState().end();
    expect(useSupportAgent.getState()).toMatchObject({ opening: null, expanded: false });
    expect(api.closeSupportAgent).not.toHaveBeenCalled();
    answer(live);
    expect(await opened).toBe(false);
    expect(api.closeSupportAgent).toHaveBeenCalledTimes(1);
    expect(useSupportAgent.getState()).toMatchObject({ status: closed, expanded: false, dialog: null });
  });

  it("a read asked before a gesture says nothing after it", async () => {
    let stale: (status: typeof live) => void = () => {};
    api.fetchSupportAgent.mockReturnValue(new Promise((resolve) => (stale = resolve)));
    api.closeSupportAgent.mockResolvedValue(closed);
    useSupportAgent.setState({ status: live });
    const read = useSupportAgent.getState().refresh();
    await useSupportAgent.getState().end();
    stale(live);
    await read;
    expect(useSupportAgent.getState().status).toEqual(closed);
  });

  it("resumes the agent set aside, and a refusal reads it again", async () => {
    useSupportAgent.setState({ status: asideSupportAgent });
    api.resumeSupportAgent.mockResolvedValue(live);
    expect(await useSupportAgent.getState().resume()).toBe(true);
    expect(useSupportAgent.getState().status).toEqual(live);
    const refused = { ...asideSupportAgent, set_aside: { idle_secs: 1800, resuming: false, refusal: "no Runner" } };
    api.resumeSupportAgent.mockRejectedValue(new Error("no Runner"));
    api.fetchSupportAgent.mockResolvedValue(refused);
    expect(await useSupportAgent.getState().resume()).toBe(false);
    await vi.waitFor(() => expect(useSupportAgent.getState().status).toEqual(refused));
  });

  it("set aside on the daemon's word: the agent is read again, its window stays", async () => {
    api.fetchSupportAgent.mockResolvedValue(asideSupportAgent);
    useSupportAgent.setState({ status: live, expanded: true });
    useSupportAgent.getState().changed(live.session, { change: "set_aside", idle_secs: 1800 });
    await vi.waitFor(() => expect(whereIs(useSupportAgent.getState())).toBe("set_aside"));
    expect(useSupportAgent.getState().expanded).toBe(true);
  });

  it("asks the live agent, and ending it hides the terminal", async () => {
    api.askSupportAgent.mockResolvedValue(live);
    api.closeSupportAgent.mockResolvedValue(closed);
    expect(await useSupportAgent.getState().ask("how many?")).toBe(true);
    expect(useSupportAgent.getState().expanded).toBe(true);
    await useSupportAgent.getState().end();
    expect(useSupportAgent.getState()).toMatchObject({ status: closed, expanded: false });
  });

  it("shows the window as soon as a question is asked, and ends it while it waits", async () => {
    useSupportAgent.setState({ status: live });
    let answer: (status: typeof live) => void = () => {};
    api.askSupportAgent.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const asked = useSupportAgent.getState().ask("how many?");
    expect(useSupportAgent.getState()).toMatchObject({ expanded: true, asking: [{ question: "how many?", refusal: null }] });
    await vi.waitFor(() => expect(api.askSupportAgent).toHaveBeenCalled());

    api.closeSupportAgent.mockResolvedValue(closed);
    await useSupportAgent.getState().end();
    answer(live);
    await asked;
    expect(useSupportAgent.getState()).toMatchObject({ status: closed, expanded: false, asking: [] });
    expect(toast).not.toHaveBeenCalled();
  });

  it("sends the questions one after the other, and keeps each one refused with why", async () => {
    useSupportAgent.setState({ status: live });
    api.fetchSupportAgent.mockResolvedValue(live);
    let refuse: (error: Error) => void = () => {};
    api.askSupportAgent.mockReturnValueOnce(new Promise((_, reject) => (refuse = reject))).mockResolvedValueOnce(live);
    const first = useSupportAgent.getState().ask("one?");
    const second = useSupportAgent.getState().ask("two?");
    await vi.waitFor(() => expect(api.askSupportAgent).toHaveBeenCalledTimes(1));
    refuse(new Error("a dialog holds its terminal"));
    expect([await first, await second]).toEqual([false, true]);
    expect(api.askSupportAgent.mock.calls).toEqual([["one?"], ["two?"]]);
    const { asking } = useSupportAgent.getState();
    expect(asking).toMatchObject([{ question: "one?", refusal: "a dialog holds its terminal" }]);
    expect(toast).not.toHaveBeenCalled();
    useSupportAgent.getState().dismissAsking(asking[0].id);
    expect(useSupportAgent.getState().asking).toEqual([]);
  });

  it("minimized, a question that was not sent is told once, and shown on demand", async () => {
    useSupportAgent.setState({ status: live });
    api.fetchSupportAgent.mockResolvedValue(live);
    api.askSupportAgent.mockRejectedValue(new Error("a dialog holds its terminal"));
    const asked = useSupportAgent.getState().ask("one?");
    useSupportAgent.getState().collapse();
    await asked;
    expect(toast).toHaveBeenCalledTimes(1);
    const [text, kind, { onAction }] = toast.mock.calls[0];
    expect([text, kind]).toEqual(["Your question was not sent to the support agent", "error"]);
    onAction();
    expect(useSupportAgent.getState()).toMatchObject({ expanded: true, asking: [{ refusal: "a dialog holds its terminal" }] });
  });

  it("asked of an agent that is gone, the question goes back to the window that opens one", async () => {
    useSupportAgent.setState({ status: live });
    api.fetchSupportAgent.mockResolvedValue(closed);
    api.askSupportAgent.mockRejectedValue(new Error("no support agent is open"));
    expect(await useSupportAgent.getState().ask("one?")).toBe(false);
    expect(useSupportAgent.getState()).toMatchObject({ expanded: false, asking: [], dialog: { question: "one?" } });
    expect(toast).toHaveBeenCalledWith("no support agent is open", "error");
  });

  it("minimizes without ending, and expands only a live agent", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    await useSupportAgent.getState().refresh();
    useSupportAgent.getState().expand();
    expect(useSupportAgent.getState().expanded).toBe(true);
    useSupportAgent.getState().collapse();
    expect(useSupportAgent.getState().expanded).toBe(false);
    expect(api.closeSupportAgent).not.toHaveBeenCalled();
    api.fetchSupportAgent.mockResolvedValue(closed);
    await useSupportAgent.getState().refresh();
    useSupportAgent.getState().expand();
    expect(useSupportAgent.getState().expanded).toBe(false);
  });

  it("asks « Still there? » on the daemon's word, and an answer anywhere closes it", async () => {
    vi.useFakeTimers({ now: 1_000_000 });
    useSupportAgent.setState({ status: live });
    const changed = useSupportAgent.getState().changed;
    changed("pdo-support-someone-else", { change: "idle", closes_at: "", closes_in_secs: 60, idle_timeout_secs: 1800 });
    expect(useSupportAgent.getState().stillThere).toBeNull();
    changed(live.session, { change: "idle", closes_at: "", closes_in_secs: 60, idle_timeout_secs: 1800 });
    expect(useSupportAgent.getState().stillThere).toEqual({ closesAt: 1_060_000, idleTimeoutSecs: 1800 });
    changed(live.session, { change: "active" });
    expect(useSupportAgent.getState().stillThere).toBeNull();
  });

  it("reads « Still there? » back on a reload, on this tab's clock", async () => {
    vi.useFakeTimers({ now: 5_000 });
    api.fetchSupportAgent.mockResolvedValue({
      ...live,
      still_there: { closes_at: "2027-01-15T08:01:00.000Z", closes_in_secs: 42, idle_timeout_secs: 60 },
    });
    await useSupportAgent.getState().refresh();
    expect(useSupportAgent.getState().stillThere).toEqual({ closesAt: 47_000, idleTimeoutSecs: 60 });
  });

  it("Keep asks the daemon and forgets the question", async () => {
    api.keepSupportAgent.mockResolvedValue(live);
    useSupportAgent.setState({ status: live, stillThere: { closesAt: 1, idleTimeoutSecs: 1800 } });
    await useSupportAgent.getState().keep();
    expect(api.keepSupportAgent).toHaveBeenCalled();
    expect(useSupportAgent.getState().stillThere).toBeNull();
  });

  it("closed for idleness: the terminal goes, a toast says why, the status is read again", async () => {
    api.fetchSupportAgent.mockResolvedValue(closed);
    useSupportAgent.setState({ status: live, expanded: true, stillThere: { closesAt: 1, idleTimeoutSecs: 1800 } });
    useSupportAgent.getState().changed(live.session, { change: "closed", idle: true });
    expect(useSupportAgent.getState()).toMatchObject({ expanded: false, stillThere: null });
    expect(toast).toHaveBeenCalledWith("The support agent closed: nobody answered “Still there?”", "info");
    await vi.waitFor(() => expect(useSupportAgent.getState().status).toEqual(closed));

    toast.mockClear();
    useSupportAgent.setState({ status: live });
    useSupportAgent.getState().changed(live.session, { change: "closed", idle: false });
    expect(toast).not.toHaveBeenCalled();
  });

  it("an opening elsewhere reads the agent again", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    useSupportAgent.setState({ status: closed });
    useSupportAgent.getState().changed(live.session, { change: "opened" });
    await vi.waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
  });

  it("an answer after the terminal was minimized lights the dot, until it is shown again", () => {
    vi.useFakeTimers({ now: 0 });
    const opened = { ...live, agent: { ...live.agent!, opened_at: "2027-01-15T08:00:00.000Z" }, last_output_at: "2027-01-15T08:00:05.000Z" };
    useSupportAgent.setState({ status: opened, expanded: true });
    useSupportAgent.getState().collapse();
    expect(unread()).toBe(false);
    // The last words on screen, told just after the minimize: no new answer.
    vi.setSystemTime(SEEN_GRACE_MS - 1);
    useSupportAgent.getState().changed(live.session, { change: "answered", last_output_at: "2027-01-15T08:00:07.000Z" });
    expect(unread()).toBe(false);
    vi.setSystemTime(SEEN_GRACE_MS + 10_000);
    useSupportAgent.getState().changed(live.session, { change: "answered", last_output_at: "2027-01-15T08:00:20.000Z" });
    expect(unread()).toBe(true);
    useSupportAgent.getState().expand();
    expect(unread()).toBe(false);
  });

  it("a reload keeps the dot of the same agent, not of another one", async () => {
    const opened = { ...live, agent: { ...live.agent!, opened_at: "2027-01-15T08:00:00.000Z" }, last_output_at: "2027-01-15T08:00:05.000Z" };
    useSupportAgent.setState({ status: opened, expanded: true });
    useSupportAgent.getState().collapse();
    useSupportAgent.setState({ seenAnswer: null });
    api.fetchSupportAgent.mockResolvedValue({ ...opened, last_output_at: "2027-01-15T08:01:00.000Z" });
    await useSupportAgent.getState().refresh();
    expect(unread()).toBe(true);

    api.fetchSupportAgent.mockResolvedValue({
      ...opened,
      agent: { ...opened.agent, opened_at: "2027-01-15T09:00:00.000Z" },
      last_output_at: "2027-01-15T09:01:00.000Z",
    });
    await useSupportAgent.getState().refresh();
    expect(unread()).toBe(false);
  });
});
