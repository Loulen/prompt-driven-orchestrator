import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import type { BulkItemResult } from "../../../lib/bulk";
import { ApiError } from "../../../shared/http/client";
import RefusedArchivesDialog from "./RefusedArchivesDialog";

/** The daemon's `409 work_not_retained` for `id`, naming `runs`. */
function refused(id: string, runs: unknown[]): BulkItemResult {
  const cause = new ApiError("1 run(s) hold work archiving would lose", { status: 409, body: { error: "work_not_retained", message: "…", runs } });
  return { id, label: `Label ${id}`, ok: false, error: cause.message, cause };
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

function open(items: BulkItemResult[]) {
  const onClose = vi.fn();
  const onArchiveAnyway = vi.fn();
  render(
    <RefusedArchivesDialog
      refused={items}
      nameOf={(id) => (id === "lost" ? "Lost run (named)" : undefined)}
      onClose={onClose}
      onArchiveAnyway={onArchiveAnyway}
    />,
  );
  return { onClose, onArchiveAnyway };
}

describe("the dialog of the refused archives", () => {
  it("lists what each would lose, the first open, and counts them in the override", () => {
    const { onClose, onArchiveAnyway } = open([
      refused("lost", [{ run_id: "lost", repos: notMerged }]),
      refused("clone", [{ run_id: "clone", repos: unreachable }]),
    ]);
    const dialog = screen.getByRole("dialog", { name: "Archive 2 runs and lose their work?" });
    expect(screen.getByTestId("bulk-refused-intro")).toHaveTextContent(
      "These runs hold work no other branch keeps (1 commit, 1 file, an unchecked clone). Archive anyway archives them and deletes that work.",
    );
    const [lost, clone] = screen.getAllByTestId("unretained-run");
    expect(lost).toHaveTextContent("Lost run (named)");
    expect(within(lost).getByTestId("unretained-commit")).toHaveTextContent("3f9a1c2");
    expect(within(lost).getByTestId("unretained-file")).toHaveTextContent("frontend/src/a.tsx");
    expect(clone).toHaveTextContent("Label clone");
    expect(within(clone).getByTestId("unretained-summary")).toHaveTextContent("an unchecked clone");
    expect(within(clone).queryByTestId("unretained-reason")).toBeNull();
    fireEvent.click(within(clone).getByTestId("unretained-toggle"));
    expect(within(clone).getByTestId("unretained-reason")).toHaveTextContent("Runner aws-1 did not answer");
    // No refused Run wears « child run »: each is a Run the person chose.
    expect(within(dialog).queryByText("child run")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Archive anyway (2)" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(onArchiveAnyway).toHaveBeenCalledTimes(1);
  });

  it("does not fold the block of a lone Run", () => {
    open([refused("lost", [{ run_id: "lost", repos: notMerged }])]);
    expect(screen.getByRole("dialog", { name: "Archive this run and lose its work?" })).toBeInTheDocument();
    expect(screen.queryByTestId("unretained-toggle")).toBeNull();
    expect(screen.getByRole("button", { name: "Archive anyway" })).toBeInTheDocument();
  });

  it("lists a child once when its parent and itself are both refused", () => {
    const child = { run_id: "child", repos: notMerged };
    open([refused("parent", [{ run_id: "parent", repos: notMerged }, child]), refused("child", [child])]);
    expect(screen.getAllByTestId("unretained-run").map((r) => r.dataset.runId)).toEqual(["parent", "child"]);
    expect(screen.getByTestId("bulk-refused-intro")).toHaveTextContent("(1 commit, 2 files)");
  });
});
