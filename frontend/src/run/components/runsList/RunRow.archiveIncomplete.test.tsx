import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { RunRowLead } from "./RunRowParts";
import RunRowAction, { IncompleteMark } from "./RunRowAction";
import GroupHeader from "../../../shared/ui/leftList/GroupHeader";
import { resetRetrying } from "../../store/runsList/retryingTeardowns";

const retryTeardown = vi.fn<(runId: string) => Promise<void>>(async () => {});
vi.mock("../../api/commands", () => ({ retryTeardown: (runId: string) => retryTeardown(runId) }));

const CAUSE = "Removing the run folder failed: Permission denied (os error 13) on /r/x/worktree/target";
const incomplete = { cause: CAUSE, left_on_disk: ["/r/x"], bytes_left: 1.4 * 1024 ** 3, at: "2026-12-17T09:42:00Z" };

const archived = (extra: Partial<RunListEntry> = {}) =>
  ({ run_id: "r1", name: "CORE-546", pipeline_name: "implement", status: "archived", ...extra }) as RunListEntry;

const noop = () => {};
const action = (props: Partial<Parameters<typeof RunRowAction>[0]> = {}) => (
  <RunRowAction
    runId="r1"
    canPause={false}
    canResume={false}
    canArchive={false}
    archiving={false}
    canForget
    refused={{}}
    onPause={noop}
    onResume={noop}
    onArchive={noop}
    onForget={noop}
    {...props}
  />
);

afterEach(() => {
  retryTeardown.mockClear();
  resetRetrying();
});

describe("an incomplete archive in the section Archived", () => {
  it("says on its second line what it left, the cause on hover", () => {
    render(<RunRowLead run={archived({ archive_incomplete: incomplete })} marks={{}} />);
    const line = screen.getByTestId("run-archive-incomplete-line");
    expect(line.textContent).toBe("Archive incomplete · 1.4 GB left on disk");
    expect(line.getAttribute("title")).toBe(CAUSE);
    expect(line.className).toContain("lp-failed");
  });

  it("keeps what it left whole when the list is narrow: only its label gives way", () => {
    render(<RunRowLead run={archived({ archive_incomplete: incomplete })} marks={{}} />);
    expect(screen.getByTestId("run-archive-incomplete-left").textContent).toBe("1.4 GB left on disk");
    expect(screen.getByTestId("run-archive-incomplete-left").className).toContain("lp-incomplete-left");
    expect(screen.getByTestId("run-archive-incomplete-label").className).toContain("lp-incomplete-label");
  });

  it("keeps its pipeline when its archive is complete", () => {
    render(<RunRowLead run={archived()} marks={{}} />);
    expect(screen.queryByTestId("run-archive-incomplete-line")).toBeNull();
    expect(screen.getByTestId("run-pipeline-name").textContent).toBe("implement");
  });

  it("marks its name with a warning", () => {
    render(<IncompleteMark incomplete={incomplete} />);
    expect(screen.getByTestId("run-archive-incomplete-mark").getAttribute("aria-label")).toBe("Archive incomplete");
  });

  it("offers Retry archive cleanup on hover, instead of Forget", async () => {
    render(action({ incomplete }));
    expect(screen.queryByTestId("forget-run-button")).toBeNull();
    fireEvent.click(screen.getByTestId("retry-archive-cleanup-button"));
    await waitFor(() => expect(retryTeardown).toHaveBeenCalledWith("r1"));
  });

  it("greys Retry archive cleanup without the archive's right", () => {
    render(action({ incomplete, refused: { cleanup: "Refused by your role" } }));
    fireEvent.click(screen.getByTestId("retry-archive-cleanup-button"));
    expect(retryTeardown).not.toHaveBeenCalled();
  });

  it("keeps Forget on another archived Run", () => {
    render(action());
    expect(screen.getByTestId("forget-run-button")).toBeTruthy();
    expect(screen.queryByTestId("retry-archive-cleanup-button")).toBeNull();
  });

  it("counts the incomplete archives in red in the header, folded or not", () => {
    const label = "1 archive incomplete: disk not reclaimed";
    const header = (collapsed: boolean, count: number) => (
      <GroupHeader
        label="Archived"
        count={3}
        incomplete={{ count, label }}
        collapsed={collapsed}
        onToggle={noop}
        allSelected={false}
        onSelectAll={noop}
        testPrefix="run-archived"
      />
    );
    const { rerender } = render(header(true, 1));
    const mark = screen.getByTestId("run-archived-incomplete");
    expect(mark.textContent).toBe("1");
    expect(mark.getAttribute("aria-label")).toBe(label);
    rerender(header(false, 1));
    expect(screen.getByTestId("run-archived-incomplete")).toBeTruthy();
    rerender(header(false, 0));
    expect(screen.queryByTestId("run-archived-incomplete")).toBeNull();
  });
});
