import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import BulkActionModal from "../../../pipeline/components/BulkActionModal";
import { ApiError } from "../../../shared/http/client";
import { archiveRefusal } from "./archiveRefusal";

/** The daemon's `409 work_not_retained` for `runId`. */
function refusal(runId: string, repos: unknown[]): ApiError {
  return new ApiError("1 run(s) hold work archiving would lose", {
    status: 409,
    body: { error: "work_not_retained", message: "…", runs: [{ run_id: runId, repos }] },
  });
}

const notMerged = [
  {
    repo: "/home/me/pdo",
    reason: "not_integrated",
    commits: [{ sha: "3f9a1c2d", subject: "feat(front): expand" }],
    files: ["frontend/src/a.tsx"],
  },
];
const unreachable = [{ repo: "/home/me/pdo", reason: "runner_unreachable", commits: [], files: [], runner: "aws-1" }];

const items = [
  { id: "kept", label: "Kept run" },
  { id: "lost", label: "Lost run" },
  { id: "clone", label: "Clone run" },
  { id: "broken", label: "Broken run" },
];

function renderBulk(force = vi.fn().mockResolvedValue(undefined)) {
  const run = vi.fn(async (id: string) => {
    if (id === "lost") throw refusal("lost", notMerged);
    if (id === "clone") throw refusal("clone", unreachable);
    if (id === "broken") throw new ApiError("run has 1 live child run(s)", { status: 409, body: { error: "run has 1 live child run(s)" } });
  });
  const onClose = vi.fn();
  const onSettled = vi.fn();
  render(
    <BulkActionModal
      destructive
      runningLabel="Cleaning up"
      title="Cleanup 4 runs?"
      description="removes worktrees"
      confirmLabel="Cleanup"
      items={items}
      run={run}
      refusal={archiveRefusal((id) => (id === "lost" ? "Lost run (named)" : undefined), force)}
      onClose={onClose}
      onSettled={onSettled}
    />,
  );
  return { run, force, onClose, onSettled };
}

describe("the bulk Cleanup's refused archives (CORE-584)", () => {
  it("tells the refused apart from the failures and lists what each would lose", async () => {
    const { onSettled, onClose } = renderBulk();
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    const modal = await screen.findByRole("dialog", { name: "1 archived, 2 refused, 1 failed" });
    expect(onClose).not.toHaveBeenCalled();
    // Close leaves the refused selected: only the archived one is deselected.
    expect(onSettled.mock.calls[0][0].succeeded.map((r: { id: string }) => r.id)).toEqual(["kept"]);

    expect(screen.getByTestId("bulk-refused-intro")).toHaveTextContent(
      "These runs hold work no other branch keeps (1 commit, 1 file, an unchecked clone). Archive anyway archives them and deletes that work; Close leaves them selected.",
    );
    const [lost, clone] = screen.getAllByTestId("unretained-run");
    // The first opens, the next folds and says its summary.
    expect(lost).toHaveTextContent("Lost run (named)");
    expect(within(lost).getByTestId("unretained-commit")).toHaveTextContent("3f9a1c2");
    expect(within(lost).getByTestId("unretained-file")).toHaveTextContent("frontend/src/a.tsx");
    expect(clone).toHaveTextContent("Clone run");
    expect(within(clone).getByTestId("unretained-summary")).toHaveTextContent("an unchecked clone");
    expect(within(clone).queryByTestId("unretained-reason")).toBeNull();
    fireEvent.click(within(clone).getByTestId("unretained-toggle"));
    expect(within(clone).getByTestId("unretained-reason")).toHaveTextContent("Runner aws-1 did not answer");
    // No refused Run wears « child run »: each is a Run the user selected.
    expect(within(modal).queryByText("child run")).toBeNull();

    // The plain failure stays in the failures list, not among the refused.
    const failures = screen.getByTestId("bulk-failures");
    expect(failures).toHaveTextContent("Broken run");
    expect(failures).not.toHaveTextContent("Lost run");
  });

  it("archives anyway the refused Runs only, with force", async () => {
    const { force, onSettled } = renderBulk();
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    const override = await screen.findByTestId("bulk-override");
    expect(override).toHaveTextContent("Archive anyway (2)");
    fireEvent.click(override);
    await waitFor(() => expect(force).toHaveBeenCalledTimes(2));
    expect(force.mock.calls.map((c) => c[0])).toEqual(["lost", "clone"]);
    await waitFor(() => expect(onSettled).toHaveBeenCalledTimes(2));
    expect(onSettled.mock.calls[1][0].succeeded.map((r: { id: string }) => r.id)).toEqual(["lost", "clone"]);
  });

  it("closes once the forced archives all succeed when nothing else failed", async () => {
    const run = vi.fn(async () => {
      throw refusal("lost", notMerged);
    });
    const force = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();
    render(
      <BulkActionModal
        destructive
        runningLabel="Cleaning up"
        title="Cleanup 1 run?"
        description="x"
        confirmLabel="Cleanup"
        items={[{ id: "lost", label: "Lost run" }]}
        run={run}
        refusal={archiveRefusal(() => undefined, force)}
        onClose={onClose}
        onSettled={() => {}}
      />,
    );
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    expect(await screen.findByRole("dialog", { name: "0 archived, 1 refused" })).toBeInTheDocument();
    expect(screen.getByTestId("bulk-refused-intro")).toHaveTextContent("This run holds work no other branch keeps (1 commit, 1 file).");
    // One Run refused: its block does not fold.
    expect(screen.queryByTestId("unretained-toggle")).toBeNull();
    fireEvent.click(screen.getByTestId("bulk-override"));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  });
});

describe("the bulk Cleanup's refused archives, edge cases", () => {
  const bulk = (run: (id: string) => Promise<void>, force = vi.fn().mockResolvedValue(undefined)) =>
    render(
      <BulkActionModal
        destructive
        runningLabel="Cleaning up"
        title="Cleanup"
        description="x"
        confirmLabel="Cleanup"
        items={[
          { id: "parent", label: "Parent" },
          { id: "child", label: "Child" },
          { id: "broken", label: "Broken run" },
        ]}
        run={run}
        refusal={archiveRefusal(() => undefined, force)}
        onClose={() => {}}
        onSettled={() => {}}
      />,
    );

  it("lists a child once when its parent and itself are both refused", async () => {
    const childLoss = { run_id: "child", repos: notMerged };
    bulk(async (id) => {
      if (id === "broken") return;
      const runs = id === "parent" ? [{ run_id: "parent", repos: notMerged }, childLoss] : [childLoss];
      throw new ApiError("refused", { status: 409, body: { error: "work_not_retained", runs } });
    });
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    await screen.findByTestId("bulk-refused");
    expect(screen.getAllByTestId("unretained-run").map((r) => r.dataset.runId)).toEqual(["parent", "child"]);
    expect(screen.getByTestId("bulk-refused-intro")).toHaveTextContent("(1 commit, 2 files)");
  });

  it("keeps the first round's failures on screen after Archive anyway", async () => {
    bulk(async (id) => {
      if (id === "broken") throw new ApiError("run has 1 live child run(s)", { status: 409, body: { error: "live" } });
      if (id === "parent") throw refusal("parent", notMerged);
    });
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    fireEvent.click(await screen.findByTestId("bulk-override"));
    expect(await screen.findByRole("dialog", { name: "1 archived, 1 failed" })).toBeInTheDocument();
    expect(screen.getByTestId("bulk-failures")).toHaveTextContent("Broken run");
  });
});
