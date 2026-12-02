import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, render, screen, fireEvent } from "@testing-library/react";
import SourceBranchField from "./SourceBranchField";
import type { BranchRef } from "../../shared/generated/BranchRef";
import type { DefaultSource } from "../../shared/generated/DefaultSource";

/**
 * CORE-380 (ADR draft-la-branche-source-par-defaut-est-distante): the field
 * offers the default branche source first and says what it is — `default`
 * for the remote's, an amber `local` without a remote — the detail on hover
 * only, never in a help line.
 */

const NOW = Date.parse("2026-11-30T12:00:00Z");

/** The detail the field's bubble says on hover (the design system's tooltip, not a `title`), its lines rejoined. */
function hoverDetail(el: HTMLElement): string {
  expect(el).not.toHaveAttribute("title");
  fireEvent.pointerEnter(el);
  fireEvent.pointerMove(el);
  act(() => {
    vi.advanceTimersByTime(400);
  });
  const bubble = screen.getByTestId("tooltip-content");
  const lines = [...bubble.children].map((line) => line.textContent ?? "");
  fireEvent.pointerLeave(el);
  return lines.join("\n");
}

const branch = (name: string, over: Partial<BranchRef> = {}): BranchRef => ({
  name,
  kind: "local",
  upstream: null,
  ahead: null,
  behind: null,
  head: false,
  last_commit_at: null,
  last_commit_subject: null,
  ...over,
});

const BRANCHES = [
  branch("main", { upstream: "origin/main", ahead: 0, behind: 3, head: true }),
  branch("develop", { upstream: "origin/develop", ahead: 0, behind: 0 }),
  branch("origin/feature", { kind: "remote" }),
];

const REMOTE_DEFAULT: DefaultSource = {
  name: "origin/main",
  kind: "remote",
  local: "main",
  ahead_of_local: 3,
  last_commit_at: null,
  last_commit_subject: null,
};

function setup(over: Partial<React.ComponentProps<typeof SourceBranchField>> = {}) {
  const onChange = vi.fn();
  render(
    <SourceBranchField
      value="origin/main"
      onChange={onChange}
      branches={BRANCHES}
      defaultSource={REMOTE_DEFAULT}
      loading={false}
      fetching={false}
      lastFetchAt={new Date(NOW - 5_000).toISOString()}
      fetchError={null}
      onFetch={vi.fn()}
      testIdPrefix="branch"
      ariaLabel="Source branch"
      {...over}
    />,
  );
  return { onChange };
}

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("the default branche source", () => {
  it("is said `default`, its detail on hover only", () => {
    setup();
    const trigger = screen.getByTestId("branch-trigger");
    expect(trigger).toHaveTextContent("origin/main");
    expect(screen.getByTestId("branch-default")).toHaveTextContent("default");
    expect(trigger).toHaveAttribute("data-default", "remote");
    expect(hoverDetail(trigger)).toBe(
      "origin/main · default branch of the remote (origin/HEAD)\nFetched just now · 3 commits ahead of your local main",
    );
  });

  it("says it is fetching while the form fetches", () => {
    setup({ fetching: true });
    expect(screen.getByTestId("branch-fetching")).toHaveTextContent("Fetching origin…");
    expect(screen.queryByTestId("branch-default")).toBeNull();
  });

  it("leads the list in its own group, the locals cut as they are below", () => {
    const { onChange } = setup({ value: "develop" });
    expect(screen.queryByTestId("branch-default")).toBeNull();
    fireEvent.click(screen.getByTestId("branch-trigger"));
    const popover = screen.getByTestId("branch-popover");
    expect(popover).toHaveTextContent("remote default");
    expect(popover).toHaveTextContent("cut as they are");
    const rows = screen.getAllByTestId("branch-option").map((o) => o.getAttribute("data-branch"));
    expect(rows).toEqual(["origin/main", "main", "develop", "origin/feature"]);
    fireEvent.mouseDown(screen.getAllByTestId("branch-option")[0]);
    expect(onChange).toHaveBeenCalledWith("origin/main");
  });

  it("without a remote: the local HEAD, an amber `local`, the reason on hover, no help line", () => {
    setup({
      value: "main",
      defaultSource: { name: "main", kind: "local_head", local: null, ahead_of_local: null, last_commit_at: null, last_commit_subject: null },
    });
    const trigger = screen.getByTestId("branch-trigger");
    expect(screen.getByTestId("branch-local")).toHaveTextContent("local");
    expect(hoverDetail(trigger)).toBe(
      "main · no remote: the Run starts from the local HEAD of main",
    );
    expect(screen.queryByText(/starts from the local HEAD/)).toBeNull();
  });

  it("a branch fixed in the Project says so", () => {
    setup({
      value: "origin/develop",
      defaultSource: { name: "origin/develop", kind: "fixed", local: "develop", ahead_of_local: 0, last_commit_at: null, last_commit_subject: null },
    });
    expect(hoverDetail(screen.getByTestId("branch-trigger"))).toBe(
      "origin/develop · source branch fixed for this repository in the Project\nFetched just now · level with your local develop",
    );
  });
});
