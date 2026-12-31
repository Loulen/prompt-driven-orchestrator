import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import CleanupConfirmModal from "./CleanupConfirmModal";
import { checkArchive } from "../api/commands";
import type { RunLoss } from "../model/retainedWork";

vi.mock("../api/commands", () => ({ checkArchive: vi.fn() }));
const mockCheck = vi.mocked(checkArchive);

const RUN_ID = "20261216-142201-a91c3f2";
const CHILD_ID = "20261215-171210-5eed5a1";

const lost: RunLoss[] = [
  {
    run_id: RUN_ID,
    repos: [
      {
        repo: "/home/me/pdo",
        reason: "not_integrated",
        commits: [
          { sha: "3f9a1c2d0000", subject: "feat(front): Ctrl+Shift+E expands the focused modal" },
          { sha: "b71e004e0000", subject: "test(front): expand shortcut on every framed dialog" },
        ],
        files: ["frontend/src/shared/ui/kit/modalFrame.tsx"],
      },
    ],
  },
];

const names: Record<string, string> = { [RUN_ID]: "CORE-572 Raccourci agrandir", [CHILD_ID]: "ACD-534 Run cap" };
const nameOf = (id: string) => names[id];

beforeEach(() => {
  mockCheck.mockReset();
});

describe("CleanupConfirmModal checks the work is retained (CORE-584)", () => {
  it("checks as it opens, the Archive button waiting for the verdict", () => {
    mockCheck.mockReturnValue(new Promise(() => {}));
    render(<CleanupConfirmModal runId={RUN_ID} onConfirm={vi.fn()} onCancel={vi.fn()} />);
    expect(mockCheck).toHaveBeenCalledWith(RUN_ID);
    expect(screen.getByTestId("cleanup-checking")).toHaveTextContent("Checking that its work is kept elsewhere…");
    expect(screen.getByTestId("cleanup-confirm-button")).toBeDisabled();
  });

  it("says a retained work is kept and archives without force", async () => {
    mockCheck.mockResolvedValue({ retained: true, losses: [] });
    const onConfirm = vi.fn(() => Promise.resolve());
    render(<CleanupConfirmModal runId={RUN_ID} onConfirm={onConfirm} onCancel={vi.fn()} />);
    expect(await screen.findByTestId("cleanup-retained")).toHaveTextContent(/^Its work is kept:/);
    const button = screen.getByTestId("cleanup-confirm-button");
    expect(button).toHaveTextContent("Archive");
    fireEvent.click(button);
    expect(onConfirm).toHaveBeenCalledWith(false);
  });

  it("lists what would be lost, by Run then repository, and archives anyway with force", async () => {
    mockCheck.mockResolvedValue({ retained: false, losses: lost });
    const onConfirm = vi.fn(() => Promise.resolve());
    const onCancel = vi.fn();
    render(<CleanupConfirmModal runId={RUN_ID} nameOf={nameOf} onConfirm={onConfirm} onCancel={onCancel} />);
    const dialog = await screen.findByRole("dialog", { name: "Archive this run and lose its work?" });
    expect(dialog).toHaveTextContent("Loses 2 commits, 1 file");
    expect(screen.getByTestId("cleanup-lost-intro")).toHaveTextContent("No other branch keeps this work. Archiving deletes it:");
    const run = screen.getByTestId("unretained-run");
    expect(run).toHaveTextContent("CORE-572 Raccourci agrandir");
    expect(run).toHaveTextContent("a91c3f2");
    expect(within(run).queryByText("child run")).toBeNull();
    // A single Run does not fold.
    expect(screen.queryByTestId("unretained-toggle")).toBeNull();
    const repo = screen.getByTestId("unretained-repo");
    expect(repo).toHaveTextContent("pdo");
    expect(repo).toHaveTextContent(`pdo/run-${RUN_ID}`);
    expect(screen.getByTestId("unretained-reason")).toHaveTextContent("not merged, no other branch holds its head");
    const commits = screen.getAllByTestId("unretained-commit");
    expect(commits[0]).toHaveTextContent("3f9a1c2");
    expect(commits[0]).toHaveTextContent("feat(front): Ctrl+Shift+E expands the focused modal");
    expect(screen.getByTestId("unretained-file")).toHaveTextContent("frontend/src/shared/ui/kit/modalFrame.tsx");
    expect(screen.getByTestId("unretained-file")).toHaveTextContent("uncommitted");
    expect(screen.getByTestId("cleanup-remedy")).toHaveTextContent("To keep it, merge or push its branch first, then archive.");

    const button = screen.getByTestId("cleanup-confirm-button");
    expect(button).toHaveTextContent("Archive anyway");
    fireEvent.click(button);
    expect(onConfirm).toHaveBeenCalledWith(true);
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("refuses the whole family for one child run, listed with its chip", async () => {
    const family: RunLoss[] = [
      ...lost,
      { run_id: CHILD_ID, repos: [{ repo: "/r/acogni-driver", reason: "not_integrated", commits: [{ sha: "41aa8b0", subject: "test(pm)" }], files: [] }] },
    ];
    mockCheck.mockResolvedValue({ retained: false, losses: family });
    render(<CleanupConfirmModal runId={RUN_ID} nameOf={nameOf} onConfirm={vi.fn()} onCancel={vi.fn()} />);
    expect(await screen.findByTestId("cleanup-lost-intro")).toHaveTextContent(
      "A child run holds work no other branch keeps. Archiving deletes it for the whole family:",
    );
    const [parent, child] = screen.getAllByTestId("unretained-run");
    expect(within(parent).queryByText("child run")).toBeNull();
    expect(within(child).getByText("child run")).toBeInTheDocument();
    expect(child).toHaveTextContent("ACD-534 Run cap");
  });

  it("shows four lines of a repository, then « + N more »", async () => {
    const many: RunLoss[] = [
      {
        run_id: RUN_ID,
        repos: [
          {
            repo: "/pdo",
            reason: "not_integrated",
            commits: Array.from({ length: 5 }, (_, i) => ({ sha: `c${i}000000`, subject: `commit ${i}` })),
            files: ["a.txt"],
          },
        ],
      },
    ];
    mockCheck.mockResolvedValue({ retained: false, losses: many });
    render(<CleanupConfirmModal runId={RUN_ID} onConfirm={vi.fn()} onCancel={vi.fn()} />);
    expect(await screen.findAllByTestId("unretained-commit")).toHaveLength(4);
    const more = screen.getByTestId("unretained-more");
    expect(more).toHaveTextContent("+ 2 more");
    fireEvent.click(more);
    expect(screen.getAllByTestId("unretained-commit")).toHaveLength(5);
    expect(screen.getByTestId("unretained-file")).toBeInTheDocument();
  });

  it("names a provided Runner that did not answer", async () => {
    mockCheck.mockResolvedValue({
      retained: false,
      losses: [{ run_id: RUN_ID, repos: [{ repo: "/pdo", reason: "runner_unreachable", commits: [], files: [], runner: "aws-1" }] }],
    });
    render(<CleanupConfirmModal runId={RUN_ID} onConfirm={vi.fn()} onCancel={vi.fn()} />);
    expect(await screen.findByTestId("unretained-reason")).toHaveTextContent(
      "Runner aws-1 did not answer: its clone could not be checked.",
    );
    expect(screen.getByRole("dialog")).toHaveTextContent("Loses an unchecked clone");
  });

  it("says the verdict is as old as the last fetch when the remote could not be read", async () => {
    const detail = "Could not refresh from the remote (timed out). Verdict as of the last fetch, 2026-12-28 13:42 UTC.";
    mockCheck.mockResolvedValue({
      retained: false,
      losses: [{ run_id: RUN_ID, repos: [{ ...lost[0].repos[0], detail }] }],
    });
    render(<CleanupConfirmModal runId={RUN_ID} onConfirm={vi.fn()} onCancel={vi.fn()} />);
    expect(await screen.findByTestId("unretained-reason")).toHaveTextContent(
      `not merged, no other branch holds its head. ${detail}`,
    );
    expect(screen.getAllByTestId("unretained-commit")).toHaveLength(2);
  });

  it("reopens on a refusal at send without checking again", () => {
    render(<CleanupConfirmModal runId={RUN_ID} refused={lost} onConfirm={vi.fn()} onCancel={vi.fn()} />);
    expect(mockCheck).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog", { name: "Archive this run and lose its work?" })).toBeInTheDocument();
    expect(screen.getByTestId("cleanup-confirm-button")).toHaveTextContent("Archive anyway");
  });

  it("lets the archive go when the check itself fails, the daemon checking again", async () => {
    mockCheck.mockRejectedValue(new Error("network down"));
    const onConfirm = vi.fn(() => Promise.resolve());
    render(<CleanupConfirmModal runId={RUN_ID} onConfirm={onConfirm} onCancel={vi.fn()} />);
    expect(await screen.findByTestId("cleanup-unchecked")).toHaveTextContent("network down");
    fireEvent.click(screen.getByTestId("cleanup-confirm-button"));
    expect(onConfirm).toHaveBeenCalledWith(false);
  });
});
