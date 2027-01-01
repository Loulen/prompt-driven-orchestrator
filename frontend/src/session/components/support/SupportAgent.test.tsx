import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentProfile } from "../../../shared/generated/AgentProfile";
import type { SupportStatusResponse } from "../../../shared/generated/SupportStatusResponse";
import { asideSupportAgent, liveSupportAgent, noSupportAgent, preparingSupportAgent } from "../../../test/fixtures/supportStatus";

const api = vi.hoisted(() => ({
  fetchSupportAgent: vi.fn(),
  openSupportAgent: vi.fn(),
  askSupportAgent: vi.fn(),
  closeSupportAgent: vi.fn(),
  keepSupportAgent: vi.fn(),
  checkSupportAgent: vi.fn(),
  resumeSupportAgent: vi.fn(),
}));
vi.mock("../../api/support", () => api);
vi.mock("../../../settings/api/agentProfiles", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchAgentProfiles: () => Promise.resolve({ profiles: PROFILES }),
}));
vi.mock("../../../settings/api/settings", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchSettings: () => Promise.resolve(SETTINGS),
}));
// The terminal itself is the core's, tested on its own: here, its bar's gestures.
vi.mock("../SessionTerminal", () => ({
  default: (p: { session: string; sessionLabel: string; toolbarIdentity: React.ReactNode; toolbarEnd: React.ReactNode; onExpand: () => void }) => (
    <div data-testid="session-terminal" data-session={p.session} data-label={p.sessionLabel}>
      {p.toolbarIdentity}
      {p.toolbarEnd}
      <button type="button" onClick={p.onExpand}>
        Collapse terminal
      </button>
    </div>
  ),
}));

vi.mock("../TmuxTerminal", () => ({
  default: (p: { session: string; paneSource: { runId: string }; held: { as: string; footer: React.ReactNode } }) => (
    <div data-testid="last-screen" data-run={p.paneSource.runId} data-as={p.held.as}>
      {p.held.footer}
    </div>
  ),
}));

import SupportAgent from "./SupportAgent";
import { foreground } from "../../../shared/lib/foreground";
import { installAgrandirShortcut } from "../../../shared/lib/agrandirShortcut";
import { OVERDUE_MS } from "./SupportStillThere";
import { useSupportAgent } from "../../store/supportAgentStore";

const profile = (id: string, name: string, harness: string, model?: string): AgentProfile =>
  ({ id, name, harness, model, created_at: "", updated_at: "" }) as AgentProfile;
const PROFILES = [profile("default", "Default", "claude"), profile("deep", "Deep", "claude", "opus"), profile("gpt", "Copilot GPT", "copilot", "gpt-5.1")];
const harness = (name: string, installed: boolean) => ({ name, source: "builtin", installed, models: [], efforts: [], has_effort: true, version: null });
const SETTINGS = {
  default_harness: { effective: "claude" },
  harness_descriptors: { path: null, names: [], harnesses: [harness("claude", true), harness("copilot", false)], rejected: [], reason: null },
};

const closed: SupportStatusResponse = { ...noSupportAgent, last_choice: { mode: "profile", profile_id: "deep" } };
const live: SupportStatusResponse = {
  ...liveSupportAgent,
  last_choice: closed.last_choice,
  agent: { ...liveSupportAgent.agent!, choice: { mode: "profile", profile_id: "deep" }, label: "Deep", effort: "high" },
};

beforeEach(() => {
  vi.clearAllMocks();
  api.checkSupportAgent.mockResolvedValue({ runner: null, refusal: null });
  useSupportAgent.setState({ status: null, dialog: null, opening: null, asking: [], expanded: false, pending: false, stillThere: null, seenAnswer: null, collapsedAt: 0 });
});

describe("the support agent's window", () => {
  it("opens on the last choice, without the harnesses not installed, and asks", async () => {
    api.fetchSupportAgent.mockResolvedValue(closed);
    api.openSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(closed));
    act(() => useSupportAgent.getState().showDialog("which Runs failed?"));
    const dialog = await screen.findByTestId("support-agent-dialog");
    await waitFor(() => expect(within(dialog).getByTestId("support-agent-choice")).toHaveAttribute("data-choice", "profile:deep"));
    expect(within(dialog).getByTestId("support-agent-question")).toHaveValue("which Runs failed?");
    fireEvent.click(within(dialog).getByTestId("support-agent-choice"));
    expect(screen.queryByTestId("support-agent-choice-choice-inherit")).toBeNull();
    expect(screen.queryByTestId("support-agent-choice-choice-gpt")).toBeNull();
    expect(screen.getByTestId("support-agent-choice-choice-default")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("support-agent-choice-choice-default"));

    const submit = within(dialog).getByTestId("support-agent-submit");
    expect(submit).toHaveTextContent("Ask");
    fireEvent.click(submit);
    await waitFor(() => expect(api.openSupportAgent).toHaveBeenCalledWith({ mode: "profile", profile_id: "default" }, "which Runs failed?", false));
    expect(await screen.findByTestId("support-agent-terminal")).toBeInTheDocument();
    expect(screen.queryByTestId("support-agent-dialog")).toBeNull();
  });

  it("opens with the question focused, the caret at its end (CORE-536)", async () => {
    api.fetchSupportAgent.mockResolvedValue(closed);
    render(<SupportAgent />);
    const question = "/pipeline-doctor source pipeline : Demo question : ";
    act(() => useSupportAgent.getState().showDialog(question));
    const field = (await screen.findByTestId("support-agent-question")) as HTMLTextAreaElement;
    await waitFor(() => expect(field).toHaveFocus());
    expect(field.selectionStart).toBe(question.length);
    expect(field.selectionEnd).toBe(question.length);
  });

  it("puts each label above its field", async () => {
    api.fetchSupportAgent.mockResolvedValue(closed);
    render(<SupportAgent />);
    act(() => useSupportAgent.getState().showDialog());
    const dialog = await screen.findByTestId("support-agent-dialog");
    const choice = await within(dialog).findByTestId("support-agent-choice");
    const fields = dialog.querySelectorAll(".sa-form__field");
    expect([...fields].map((f) => f.firstElementChild?.textContent)).toEqual(["Agent", "Question"]);
    expect(fields[0]).toContainElement(choice);
    expect(fields[1]).toContainElement(within(dialog).getByTestId("support-agent-question"));
  });

  it("says Open without a question, and Enter in the question opens", async () => {
    api.fetchSupportAgent.mockResolvedValue(closed);
    api.openSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    act(() => useSupportAgent.getState().showDialog());
    const dialog = await screen.findByTestId("support-agent-dialog");
    expect(within(dialog).getByTestId("support-agent-submit")).toHaveTextContent("Open");
    expect(dialog).toHaveTextContent("Enter: open with the last choice");
    fireEvent.keyDown(within(dialog).getByTestId("support-agent-question"), { key: "Enter" });
    await waitFor(() => expect(api.openSupportAgent).toHaveBeenCalled());
  });

  it("opens once on Ctrl+Enter, and Escape cancels", async () => {
    api.fetchSupportAgent.mockResolvedValue(closed);
    api.openSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    act(() => useSupportAgent.getState().showDialog("why?"));
    const dialog = await screen.findByTestId("support-agent-dialog");
    await waitFor(() => expect(within(dialog).getByTestId("support-agent-submit")).toBeEnabled());
    fireEvent.keyDown(within(dialog).getByTestId("support-agent-question"), { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(api.openSupportAgent).toHaveBeenCalledTimes(1));

    act(() => useSupportAgent.getState().showDialog("again"));
    const again = await screen.findByTestId("support-agent-dialog");
    fireEvent(again, new Event("cancel", { cancelable: true }));
    await waitFor(() => expect(screen.queryByTestId("support-agent-dialog")).toBeNull());
    expect(api.openSupportAgent).toHaveBeenCalledTimes(1);
  });

  it("with an agent open, warns that opening another ends it, and can ask the open one instead", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    api.askSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    act(() => useSupportAgent.getState().showDialog("how do I create a Trigger?"));
    const dialog = await screen.findByTestId("support-agent-dialog");
    const warning = within(dialog).getByRole("status");
    expect(warning).toHaveTextContent("claude is open");
    expect(warning).toHaveTextContent("Opening Deep ends its conversation.");
    expect(warning.querySelector("svg.lucide-triangle-alert")).not.toBeNull();
    expect(within(dialog).getByTestId("support-agent-submit")).toHaveTextContent("Close claude and open");
    fireEvent.click(within(dialog).getByTestId("support-agent-ask-open"));
    await waitFor(() => expect(api.askSupportAgent).toHaveBeenCalledWith("how do I create a Trigger?"));
    expect(api.openSupportAgent).not.toHaveBeenCalled();
  });

  it("replaces the open agent on « Close and open »", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    api.openSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    act(() => useSupportAgent.getState().showDialog("hi"));
    fireEvent.click(await screen.findByTestId("support-agent-submit"));
    await waitFor(() => expect(api.openSupportAgent).toHaveBeenCalledWith(expect.anything(), "hi", true));
  });
});

describe("the support agent's enlarged terminal", () => {
  it("shows its harness and combination, minimizes without ending, and ends on End session", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    api.closeSupportAgent.mockResolvedValue({ ...live, alive: false, agent: null });
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    act(() => useSupportAgent.getState().expand());
    const identity = await screen.findByTestId("support-agent-identity");
    expect(identity).toHaveTextContent("Support agent");
    expect(identity).toHaveTextContent("claude · opus");
    expect(identity.querySelector('[data-harness-logo="claude"]')).not.toBeNull();

    fireEvent.click(screen.getByText("Collapse terminal"));
    expect(screen.queryByTestId("support-agent-terminal")).toBeNull();
    expect(api.closeSupportAgent).not.toHaveBeenCalled();

    act(() => useSupportAgent.getState().expand());
    fireEvent.click(await screen.findByTestId("support-agent-end"));
    await waitFor(() => expect(api.closeSupportAgent).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByTestId("support-agent-terminal")).toBeNull());
  });

  // CORE-425: the Agrandir shortcut does not touch it, nor the node's terminal under it.
  it("is no target of the Agrandir shortcut, and hides the node's terminal from it", async () => {
    const nodeTerminal = vi.fn();
    const offNode = foreground.register({ kind: "target", layer: "terminal", toggle: nodeTerminal });
    const uninstall = installAgrandirShortcut();
    try {
      api.fetchSupportAgent.mockResolvedValue(live);
      render(<SupportAgent />);
      await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
      act(() => useSupportAgent.getState().expand());
      await screen.findByTestId("support-agent-terminal");
      // The app under the overlay does not get the chord either.
      const app = vi.fn();
      window.addEventListener("keydown", app);
      act(() => {
        document.body.dispatchEvent(
          new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }),
        );
      });
      expect(screen.getByTestId("support-agent-terminal")).toBeInTheDocument();
      expect(nodeTerminal).not.toHaveBeenCalled();
      window.removeEventListener("keydown", app);
      expect(app).not.toHaveBeenCalled();
    } finally {
      uninstall();
      offNode();
    }
  });
});

describe("an agent its Runner prepares", () => {
  const provided = { ...closed, runners_provided: true };

  it("shows at the click where it is prepared and the question it answers first, without waiting", async () => {
    api.fetchSupportAgent.mockResolvedValue(provided);
    api.checkSupportAgent.mockResolvedValue({ runner: "aws-1", refusal: null });
    let answer: (status: SupportStatusResponse) => void = () => {};
    api.openSupportAgent.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(provided));
    act(() => useSupportAgent.getState().showDialog("Which Runs are in progress?"));
    const dialog = await screen.findByTestId("support-agent-dialog");
    await waitFor(() => expect(api.checkSupportAgent).toHaveBeenCalledWith({ mode: "profile", profile_id: "deep" }));
    await act(async () => {});
    fireEvent.click(within(dialog).getByTestId("support-agent-submit"));

    const preparing = await screen.findByTestId("support-agent-preparing");
    expect(screen.queryByTestId("support-agent-dialog")).toBeNull();
    expect(within(preparing).getByRole("status")).toHaveTextContent("Preparing on aws-1It answers first:Which Runs are in progress?");
    expect(within(preparing).getByTestId("support-agent-identity")).toHaveTextContent("claude · opus");

    // The daemon answered: its Runner still prepares it, then its terminal is there.
    api.fetchSupportAgent.mockResolvedValue(live);
    await act(async () => answer(preparingSupportAgent));
    expect(screen.getByTestId("support-agent-preparing")).toHaveTextContent("Preparing on aws-1");
    await act(() => useSupportAgent.getState().refresh());
    const terminal = await screen.findByTestId("session-terminal");
    expect(terminal).toHaveAttribute("data-session", live.terminal);
    expect(terminal).toHaveAttribute("data-label", "pdo-support-operator");
    expect(screen.queryByTestId("support-agent-preparing")).toBeNull();
  });

  it("minimizes, and ends, while it is prepared", async () => {
    api.fetchSupportAgent.mockResolvedValue(preparingSupportAgent);
    api.closeSupportAgent.mockResolvedValue(closed);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(preparingSupportAgent));
    act(() => useSupportAgent.getState().expand());
    fireEvent.click(await screen.findByTestId("support-agent-minimize"));
    expect(screen.queryByTestId("support-agent-terminal")).toBeNull();
    act(() => useSupportAgent.getState().expand());
    fireEvent.click(await screen.findByTestId("support-agent-end"));
    await waitFor(() => expect(api.closeSupportAgent).toHaveBeenCalled());
  });
});

describe("an agent set aside", () => {
  async function shown(status = asideSupportAgent) {
    api.fetchSupportAgent.mockResolvedValue(status);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(status));
    act(() => useSupportAgent.getState().expand());
    return screen.findByTestId("support-set-aside-foot");
  }

  it("keeps its last screen, says why it stopped, and a question resumes it", async () => {
    api.askSupportAgent.mockResolvedValue(live);
    const foot = await shown();
    expect(screen.getByTestId("last-screen")).toHaveAttribute("data-run", asideSupportAgent.run_id);
    expect(foot).toHaveTextContent("Set aside after 30 min without a question. It keeps its conversation.");
    const ask = () => within(foot).getByTestId("support-aside-ask");
    expect(ask()).toHaveAttribute("aria-disabled", "true");
    fireEvent.change(within(foot).getByPlaceholderText("Ask a question to resume it"), { target: { value: " and now? " } });
    expect(ask()).not.toHaveAttribute("aria-disabled");
    fireEvent.click(ask());
    await waitFor(() => expect(api.askSupportAgent).toHaveBeenCalledWith("and now?"));
    expect(await screen.findByTestId("session-terminal")).toBeInTheDocument();
  });

  it("resumes without a question", async () => {
    const resuming = { ...asideSupportAgent, set_aside: { ...asideSupportAgent.set_aside!, resuming: true } };
    api.resumeSupportAgent.mockResolvedValue(resuming);
    const foot = await shown();
    fireEvent.click(within(foot).getByTestId("support-aside-resume"));
    await waitFor(() => expect(screen.getByTestId("support-set-aside-foot")).toHaveTextContent("Resuming on aws-1…"));
    expect(screen.queryByTestId("support-aside-resume")).toBeNull();
  });

  it("says why its resume was refused, and keeps the question that did not go", async () => {
    api.askSupportAgent.mockRejectedValue(new Error("no Runner is connected"));
    const refusal = "No Runner is connected";
    const foot = await shown({ ...asideSupportAgent, set_aside: { idle_secs: null, resuming: false, refusal } });
    expect(foot).toHaveTextContent("Set aside. It keeps its conversation.");
    expect(within(foot).getByTestId("support-aside-refusal")).toHaveTextContent("Resume refused: No Runner is connected");
    const field = within(foot).getByTestId("support-aside-question");
    fireEvent.change(field, { target: { value: "again" } });
    fireEvent.click(within(foot).getByTestId("support-aside-ask"));
    await waitFor(() => expect(api.askSupportAgent).toHaveBeenCalled());
    expect(await screen.findByTestId("support-agent-asking")).toHaveTextContent("No Runner is connected");
    expect(screen.queryByTestId("support-aside-refusal")).toBeNull();
    expect(screen.getByTestId("support-aside-question")).toHaveValue("again");
  });
});

describe("a question the agent does not read at once", () => {
  async function asked(question: string) {
    api.fetchSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    act(() => void useSupportAgent.getState().ask(question));
    await screen.findByTestId("session-terminal");
  }

  it("is said to wait under the terminal once that lasts, until it is read", async () => {
    let answer: (status: SupportStatusResponse) => void = () => {};
    api.askSupportAgent.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    await asked("and now?");
    expect(screen.queryByTestId("support-agent-asking")).toBeNull();
    const waiting = await screen.findByTestId("support-agent-asking", {}, { timeout: 3_000 });
    expect(waiting).toHaveTextContent("Waiting for the agent to read");
    expect(waiting).toHaveTextContent("and now?");
    expect(screen.getByTestId("support-agent-end")).toBeEnabled();
    await act(async () => answer(live));
    expect(screen.queryByTestId("support-agent-asking")).toBeNull();
  });

  it("is kept with the whole reason when it was not sent, and asked again", async () => {
    const why = "your support agent does not read questions now, and yours was not sent. Look at its terminal, then ask again";
    api.askSupportAgent.mockRejectedValueOnce(new Error(why)).mockResolvedValueOnce(live);
    await asked("and now?");
    const refused = await screen.findByRole("alert");
    expect(refused).toHaveTextContent("Your question was not sent");
    expect(refused).toHaveTextContent(why.slice(1));
    expect(refused).toHaveTextContent("and now?");
    fireEvent.click(screen.getByTestId("support-asking-again"));
    await waitFor(() => expect(api.askSupportAgent).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByTestId("support-agent-asking")).toBeNull());
  });
});

describe("an agent that would not open", () => {
  const refusal = {
    code: "harness_not_carried",
    harness: "claude",
    reason: "aws-1 carries pi.",
    remedy: "Choose another agent, or ask an Administrator to install claude there.",
  };

  it("is refused before a question is written, and another choice lifts it", async () => {
    api.fetchSupportAgent.mockResolvedValue({ ...closed, runners_provided: true });
    api.checkSupportAgent.mockImplementation((choice: { profile_id?: string }) =>
      Promise.resolve(choice.profile_id === "gpt" ? { runner: "aws-1", refusal: null } : { runner: null, refusal }),
    );
    render(<SupportAgent />);
    act(() => useSupportAgent.getState().showDialog());
    const dialog = await screen.findByTestId("support-agent-dialog");
    const banner = await within(dialog).findByRole("alert");
    expect(banner).toHaveTextContent("No Runner carries claude");
    expect(banner).toHaveTextContent("aws-1 carries pi. Choose another agent, or ask an Administrator to install claude there.");
    const submit = () => within(dialog).getByTestId("support-agent-submit");
    expect(submit()).toHaveAttribute("aria-disabled", "true");
    fireEvent.keyDown(within(dialog).getByTestId("support-agent-question"), { key: "Enter" });
    expect(api.openSupportAgent).not.toHaveBeenCalled();

    // A harness this machine lacks is offered: a Runner may carry it.
    fireEvent.click(within(dialog).getByTestId("support-agent-choice"));
    fireEvent.click(screen.getByTestId("support-agent-choice-choice-gpt"));
    await waitFor(() => expect(within(dialog).queryByRole("alert")).toBeNull());
    expect(submit()).not.toHaveAttribute("aria-disabled");
  });

  it("without a Runner, says so", async () => {
    api.fetchSupportAgent.mockResolvedValue({ ...closed, runners_provided: true });
    const reason = "No Runner is connected: aws-1 was lost 12 minutes ago. It opens again once a Runner is back.";
    api.checkSupportAgent.mockResolvedValue({ runner: null, refusal: { code: "no_runner", harness: "claude", reason, remedy: null } });
    render(<SupportAgent />);
    act(() => useSupportAgent.getState().showDialog());
    const banner = await screen.findByRole("alert");
    expect(banner).toHaveTextContent("The support agent has no Runner to run on");
    expect(banner).toHaveTextContent(reason);
  });
});

describe("« Still there? »", () => {
  const ask = () =>
    act(() =>
      useSupportAgent.getState().changed(live.session, { change: "idle", closes_at: "", closes_in_secs: 60, idle_timeout_secs: 1800 }),
    );

  it("says how long it had no input and counts down; Keep, focused, keeps it", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    api.keepSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    ask();
    const dialog = await screen.findByTestId("support-still-there");
    expect(dialog).toHaveAccessibleName("Still there?");
    expect(dialog).toHaveTextContent("The claude support agent has had no input for 30 min.");
    expect(within(dialog).getByTestId("support-still-there-countdown")).toHaveTextContent("0:60");
    expect(dialog.querySelector("svg.lucide-clock")).not.toBeNull();
    const keep = within(dialog).getByTestId("support-still-there-keep");
    expect(keep).toHaveFocus();
    fireEvent.click(keep);
    await waitFor(() => expect(api.keepSupportAgent).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByTestId("support-still-there")).toBeNull());
  });

  it("Escape is Keep", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    api.keepSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    ask();
    fireEvent.keyDown(await screen.findByTestId("support-still-there"), { key: "Escape" });
    await waitFor(() => expect(api.keepSupportAgent).toHaveBeenCalled());
    expect(api.closeSupportAgent).not.toHaveBeenCalled();
  });

  it("Close now ends the agent", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    api.closeSupportAgent.mockResolvedValue(closed);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    ask();
    fireEvent.click(await screen.findByTestId("support-still-there-close"));
    await waitFor(() => expect(api.closeSupportAgent).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByTestId("support-still-there")).toBeNull());
  });

  it("an answer in another tab closes it here", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    ask();
    await screen.findByTestId("support-still-there");
    act(() => useSupportAgent.getState().changed(live.session, { change: "active" }));
    await waitFor(() => expect(screen.queryByTestId("support-still-there")).toBeNull());
    expect(api.keepSupportAgent).not.toHaveBeenCalled();
  });

  it("reads the agent again when the countdown ended long ago and nothing came", async () => {
    api.fetchSupportAgent.mockResolvedValue(live);
    render(<SupportAgent />);
    await waitFor(() => expect(useSupportAgent.getState().status).toEqual(live));
    api.fetchSupportAgent.mockClear();
    act(() =>
      useSupportAgent.setState({ stillThere: { closesAt: Date.now() - OVERDUE_MS - 1_000, idleTimeoutSecs: 1800 } }),
    );
    await waitFor(() => expect(api.fetchSupportAgent).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByTestId("support-still-there")).toBeNull());
  });
});

