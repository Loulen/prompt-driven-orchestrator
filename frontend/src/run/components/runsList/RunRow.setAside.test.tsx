import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { SetAside } from "../../../shared/generated/SetAside";
import { RunRowLead, SetAsideMark } from "./RunRowParts";

function entry(setAside?: Partial<SetAside>): RunListEntry {
  return {
    run_id: "r1",
    name: "grilling",
    pipeline_name: "grill-orchestrate",
    status: "awaiting_user",
    ...(setAside ? { set_aside: { since: "2026-12-08T16:42:00Z", runner_name: "aws-1", phase: "set_aside", ...setAside } } : {}),
  } as RunListEntry;
}

function lead(run: RunListEntry): string | null {
  render(
    <>
      <RunRowLead run={run} marks={{}} />
      <span data-testid="deco">
        <SetAsideMark run={run} />
      </span>
    </>,
  );
  return screen.queryByTestId("run-set-aside")?.textContent ?? null;
}

describe("a Run set aside, in the Runs list", () => {
  it("says on its second line that it awaits you and takes no place, with a moon among its marks", () => {
    expect(lead(entry({}))).toBe("set aside · awaits you · no place taken");
    expect(screen.getByTestId("run-set-aside-mark").getAttribute("aria-label")).toBe("Set aside");
    expect(screen.queryByTestId("run-pipeline-name")).toBeNull();
  });

  it("says its place in line while it waits for a Runner to resume", () => {
    expect(lead(entry({ phase: "waiting", queue_rank: 1 }))).toBe("waiting for a Runner to resume · 1st");
    expect(screen.getByTestId("run-set-aside-mark")).toBeTruthy();
  });

  it("says where it resumes, without the moon: it takes a place again", () => {
    expect(lead(entry({ phase: "resuming", resuming_on: "aws-2" }))).toBe("resuming on aws-2…");
    expect(screen.queryByTestId("run-set-aside-mark")).toBeNull();
  });

  it("keeps its pipeline on a Run on its Runner", () => {
    expect(lead(entry())).toBeNull();
    expect(screen.getByTestId("run-pipeline-name").textContent).toBe("grill-orchestrate");
    expect(screen.queryByTestId("run-set-aside-mark")).toBeNull();
  });
});
