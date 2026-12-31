/**
 * The page of a Run de session: its terminal in the centre, or its last screen
 * once it is set aside or ended; what it is, what opened it and what it cost at
 * the right.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../../../shared/generated/RunState";
import { ApiError } from "../../../shared/http/client";
import type { HostedSessionView } from "../../model/hostedSession";

const { hosted, follow, reply, terminal, frozen } = vi.hoisted(() => ({
  hosted: { fetchHostedSession: vi.fn(), fetchHostedSessionEvents: vi.fn(), fetchHostedLiveArtifacts: vi.fn() },
  follow: vi.fn(),
  reply: vi.fn(),
  terminal: vi.fn(),
  frozen: vi.fn(),
}));
vi.mock("../../../run/store/useDaemonSocket", () => {
  const subscribe = () => () => {};
  return { subscribe, useDaemonSocket: () => ({ status: "connected", subscribe }), useDaemonStreamStatus: () => "connected" };
});
vi.mock("../../api/hostedSessions", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/hostedSessions")>()),
  ...hosted,
}));
vi.mock("../../api/sessions", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/sessions")>()),
  replyToNode: reply,
}));
vi.mock("../../../shared/extensions/deepLink", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../shared/extensions/deepLink")>()),
  followDeepLink: follow,
}));
vi.mock("../../../settings/api/settings", () => ({
  fetchSettings: vi.fn().mockResolvedValue({ default_harness: { effective: "claude" }, harness_descriptors: null }),
}));
vi.mock("../../../settings/api/agentProfiles", () => ({ fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }) }));
vi.mock("../../../settings/api/agentDefault", () => ({ fetchAgentDefault: vi.fn().mockResolvedValue({ profile_id: null }) }));
vi.mock("../../../workspace/api/projects", () => ({ fetchProjects: vi.fn().mockResolvedValue([]) }));
vi.mock("../SessionTerminal", () => ({
  default: (props: { session: string }) => {
    terminal(props);
    return <div data-testid="live-terminal" />;
  },
}));
vi.mock("../TmuxTerminal", () => ({
  default: (props: { held?: { footer?: React.ReactNode } | null }) => {
    frozen(props);
    return <div data-testid="last-screen">{props.held?.footer}</div>;
  },
}));

import SessionRunCenter from "./SessionRunCenter";
import SessionRunPane from "./SessionRunPane";

const RUN = "20261231-080129-7c7c339";
const SESSION = `pdo-${RUN}-__session__-iter-1`;

function run(over: Partial<RunState> = {}): RunState {
  return {
    run_id: RUN,
    status: "running",
    pipeline_name: "Sketch to spec",
    session: { extension: "demo", kind: "Canvas", name: "Sprint board", link: "#/ext/demo/topbar/board" },
    target_repo: "/work/atlas-web",
    source_branch: "main",
    fork_sha: "0123456789abcdef",
    runner: "r-1",
    runner_name: "aws-1",
    created_by: { kind: "local_operator" },
    cost: { usd: 1.84, partial: false, unpriced_models: [], uncosted_harnesses: [], by_harness: [] },
    nodes: {},
    node_defs: [],
    ...over,
  } as unknown as RunState;
}

function session(over: Partial<HostedSessionView> = {}): HostedSessionView {
  const now = new Date().toISOString();
  return {
    id: SESSION,
    extension: "demo",
    key: "k",
    kind: "agent",
    config: { harness: "claude" },
    folder: { kind: "project_repo" },
    cwd: `/runs/${RUN}/worktree`,
    project: null,
    started_by: null,
    state: "running",
    end_reason: null,
    run_id: RUN,
    terminal_zoom: 100,
    created_at: now,
    updated_at: now,
    driving: null,
    ...over,
  };
}

/** The rows of « Session », by their key. */
function details(): Record<string, string | null> {
  const terms = [...within(screen.getByTestId("session-run-details")).getAllByRole("term")];
  return Object.fromEntries(terms.map((dt) => [dt.textContent, dt.nextElementSibling!.textContent]));
}

beforeEach(() => {
  localStorage.clear();
  for (const mock of [follow, reply, terminal, frozen]) mock.mockReset();
  hosted.fetchHostedSession.mockReset().mockResolvedValue(session());
  hosted.fetchHostedSessionEvents.mockReset().mockResolvedValue([]);
  hosted.fetchHostedLiveArtifacts.mockReset().mockResolvedValue([]);
});

describe("the page of a Run de session, at the right", () => {
  it("says what opened it, where it works, who started it and its cost", async () => {
    render(<SessionRunPane run={run()} />);
    expect(await screen.findByTestId("hosted-session-state")).toHaveTextContent("Running");
    expect(screen.getByRole("heading", { name: "Sketch to spec" })).toBeInTheDocument();
    expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Details", "Events0"]);
    expect(details()).toEqual({
      "Opened from": "Canvas · Sprint board",
      Repository: "atlas-web",
      Branch: `pdo/run-${RUN}`,
      "Cut from": "main",
      Runner: "aws-1",
      "Started by": "Local operator",
      Cost: "~$1.84",
    });
    expect(screen.getByTestId("hosted-live-artifacts")).toHaveTextContent("No live artifact yet");
    expect(screen.getByTestId("hosted-session-terminate")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open the Canvas" }));
    expect(follow).toHaveBeenCalledWith("#/ext/demo/topbar/board");
  });

  it("says it has no repository, and that its place was given back", async () => {
    hosted.fetchHostedSession.mockResolvedValue(session({ folder: { kind: "empty" }, state: "awaiting_user", wait_message: "Which name?" }));
    render(
      <SessionRunPane
        run={run({
          no_repo: true,
          target_repo: undefined,
          status: "awaiting_user",
          session: { extension: "demo", kind: "Support agent" },
          set_aside: { phase: "set_aside", since: new Date().toISOString() } as RunState["set_aside"],
        })}
      />,
    );
    expect(await screen.findByTestId("hosted-session-waiting")).toHaveTextContent("Which name?");
    expect(details()).toMatchObject({ Repository: "None: an empty folder", Runner: "None: its place was given back" });
    expect(Object.keys(details())).not.toContain("Branch");
    expect(screen.queryByTestId("session-open-origin")).toBeNull();
  });

  it("names the folder of the machine it was opened in", async () => {
    hosted.fetchHostedSession.mockResolvedValue(session({ folder: { kind: "path", path: "/work/shop" }, cwd: "/work/shop" }));
    render(<SessionRunPane run={run({ no_repo: true, target_repo: undefined })} />);
    await waitFor(() => expect(details()).toMatchObject({ Folder: "/work/shop" }));
    expect(Object.keys(details())).not.toContain("Repository");
  });

  it("names the repository of its project it was opened in, used as it is", async () => {
    hosted.fetchHostedSession.mockResolvedValue(session({ folder: { kind: "project_repo" }, cwd: "/work/shop" }));
    render(<SessionRunPane run={run({ no_repo: true, target_repo: undefined })} />);
    await waitFor(() => expect(details()).toMatchObject({ Folder: "/work/shop" }));
    expect(Object.keys(details())).not.toContain("Repository");
  });

  it("claims no folder until its session says it, nor once archived", async () => {
    hosted.fetchHostedSession.mockRejectedValue(new ApiError("No such session", { status: 404 }));
    render(<SessionRunPane run={run({ status: "archived", no_repo: true, target_repo: undefined })} />);
    expect(details()).toMatchObject({ Folder: "—" });
    await waitFor(() => expect(details()).toMatchObject({ Folder: "Unknown" }));
    expect(Object.keys(details())).not.toContain("Repository");
  });

  it("keeps what its Run says once archived", async () => {
    hosted.fetchHostedSession.mockRejectedValue(new ApiError("No such session", { status: 404 }));
    render(<SessionRunPane run={run({ status: "archived" })} />);
    expect(details()).toMatchObject({ "Opened from": "Canvas · Sprint board", Cost: "~$1.84" });
    expect(screen.getByTestId("session-run-pane")).toHaveTextContent("Archived");
    expect(screen.queryByTestId("hosted-session-terminate")).toBeNull();
    expect(screen.queryByRole("tab")).toBeNull();
  });
});

describe("the page of a Run de session, in the centre", () => {
  it("is its live terminal", async () => {
    render(<SessionRunCenter runId={RUN} run={run()} />);
    expect(await screen.findByTestId("live-terminal")).toBeInTheDocument();
    expect(terminal).toHaveBeenCalledWith(expect.objectContaining({ session: SESSION }));
  });

  it("is its last screen once ended, and nothing before its Run is read", async () => {
    const { rerender } = render(<SessionRunCenter runId={RUN} run={null} />);
    expect(screen.getByTestId("session-run-center")).toBeEmptyDOMElement();
    rerender(<SessionRunCenter runId={RUN} run={run({ status: "halted" })} />);
    expect(await screen.findByTestId("last-screen")).toBeInTheDocument();
    expect(frozen).toHaveBeenCalledWith(
      expect.objectContaining({ session: SESSION, status: "stopped", held: null, paneSource: { runId: RUN, nodeId: "__session__", iter: 1 } }),
    );
  });

  it("takes an answer that resumes it while it is set aside, and keeps a refused one", async () => {
    const since = new Date(Date.now() - 31 * 60_000).toISOString();
    render(
      <SessionRunCenter
        runId={RUN}
        run={run({ status: "awaiting_user", set_aside: { phase: "set_aside", since } as RunState["set_aside"] })}
      />,
    );
    const foot = await screen.findByTestId("session-set-aside-foot");
    expect(foot).toHaveTextContent("Set aside 31 min ago: its place went to others.");
    expect(within(foot).getByTestId("session-resume")).toHaveTextContent("Resume");
    const field = within(foot).getByRole("textbox", { name: "Answer to resume it" });
    // Greyed, the button is another element: found again at each gesture.
    const send = () => within(foot).getByTestId("session-answer-send");
    expect(send()).toHaveAttribute("aria-disabled", "true");

    reply.mockRejectedValueOnce(new Error("no place"));
    fireEvent.change(field, { target: { value: "Call it Atlas" } });
    fireEvent.click(send());
    expect(await screen.findByTestId("session-answer-status")).toHaveTextContent("Not sent: no place. Your text is kept.");
    expect(field).toHaveValue("Call it Atlas");

    reply.mockResolvedValueOnce({ pilot_elsewhere: false, set_aside: { phase: "waiting" } });
    fireEvent.click(send());
    await waitFor(() => expect(field).toHaveValue(""));
    expect(reply).toHaveBeenLastCalledWith(RUN, "__session__", 1, "Call it Atlas");
    expect(screen.getByTestId("session-answer-status")).toHaveTextContent("Kept · delivered when it resumes");
  });
});
