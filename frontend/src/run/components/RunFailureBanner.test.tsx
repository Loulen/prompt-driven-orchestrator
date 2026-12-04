import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import RunFailureBanner from "./RunFailureBanner";

const openNewRunAgain = vi.fn<(prefill: unknown, pipelineId?: string | null) => boolean>(() => true);
vi.mock("../../shared/extensions/newRun", () => ({
  openNewRunAgain: (prefill: unknown, pipelineId?: string | null) => openNewRunAgain(prefill, pipelineId),
}));

// The location's buttons, as the extensions' contributions would get them.
const actionsAt: Array<{ location: string; extra: { failure: Record<string, unknown> } }> = [];
vi.mock("../../shared/extensions/ExtensionActions", () => ({
  ExtensionActionButtons: (props: { location: string; extra: { failure: Record<string, unknown> } }) => {
    actionsAt.push(props);
    return <span data-testid={`extension-actions-${props.location}`} />;
  },
}));

afterEach(() => {
  openNewRunAgain.mockClear();
  actionsAt.length = 0;
});

const reason =
  "The Run is refused: the daemon's git credentials were refused for git.example.com while cloning. Add a token.";

function failedRun(extra: Partial<RunState> = {}): RunState {
  return {
    run_id: "20261204-181200-ab12cd3",
    status: "failed",
    pipeline_name: "implement",
    pipeline_id: "pipe-1",
    project_id: "p1",
    target_repo: "/src/api",
    input: "Fix the login",
    failure_reason: reason,
    preparation_failure: {
      runner: "8f1c",
      runner_name: "box-1",
      phase: "cloning",
      cause: "the daemon's git credentials were refused for git.example.com while cloning",
      remedy: "Add a token.",
      code: "git_credentials_refused",
    },
    ...extra,
  } as RunState;
}

describe("the banner of a Run whose preparation failed (CORE-442)", () => {
  it("titles where it failed, then says its cause and its remedy apart", () => {
    render(<RunFailureBanner run={failedRun()} />);
    const banner = screen.getByTestId("run-failure-reason");
    expect(banner).toHaveTextContent("Clone failed on box-1");
    expect(screen.getByTestId("run-failure-reason-text").textContent).toBe(
      "Cause: the daemon's git credentials were refused for git.example.com while cloning\nRemedy: Add a token.",
    );
    expect(screen.getByRole("alert")).toBeInTheDocument();
  });

  it("starts again in New Run, on the Run's Projet, repository, prompt and pipeline", () => {
    render(<RunFailureBanner run={failedRun()} />);
    fireEvent.click(screen.getByTestId("run-start-again"));
    expect(openNewRunAgain).toHaveBeenCalledWith(
      { project: "p1", repositories: ["/src/api"], input: "Fix the login" },
      "pipe-1",
    );
  });

  it("hands the failure to the extensions' actions, so one shows for the refusal it remedies", () => {
    render(<RunFailureBanner run={failedRun()} />);
    expect(screen.getByTestId("extension-actions-run/failure")).toBeInTheDocument();
    expect(actionsAt.at(-1)?.extra.failure).toEqual({
      reason,
      phase: "cloning",
      cause: "the daemon's git credentials were refused for git.example.com while cloning",
      remedy: "Add a token.",
      code: "git_credentials_refused",
    });
  });
});

describe("the banner of any other non-green Run", () => {
  it("says the reason whole, offers no Start again, and still hands the failure to the extensions", () => {
    render(<RunFailureBanner run={failedRun({ preparation_failure: undefined, failure_reason: "node `build` exited 1" })} />);
    expect(screen.getByTestId("run-failure-reason")).toHaveTextContent("Failed");
    expect(screen.getByTestId("run-failure-reason-text")).toHaveTextContent("node `build` exited 1");
    expect(screen.queryByTestId("run-start-again")).toBeNull();
    expect(actionsAt.at(-1)?.extra.failure).toMatchObject({ reason: "node `build` exited 1", code: null, phase: null });
  });

  it("a halted Run has no failure actions", () => {
    render(<RunFailureBanner run={failedRun({ status: "halted", preparation_failure: undefined, failure_reason: "stopped" })} />);
    expect(screen.getByTestId("run-failure-reason")).toHaveTextContent("Halted");
    expect(screen.queryByTestId("extension-actions-run/failure")).toBeNull();
  });

  it("renders nothing without a reason", () => {
    render(<RunFailureBanner run={failedRun({ failure_reason: undefined })} />);
    expect(screen.queryByTestId("run-failure-reason")).toBeNull();
  });
});
