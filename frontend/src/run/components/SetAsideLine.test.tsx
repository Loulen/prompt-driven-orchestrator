import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import type { SetAside } from "../../shared/generated/SetAside";
import { clockOf } from "../model/setAside";
import { SetAsideLine } from "./SetAsideLine";

const SINCE = "2026-12-08T16:42:00Z";

function run(setAside?: Partial<SetAside>, asideNodes = 1): RunState {
  const nodes = Object.fromEntries(
    Array.from({ length: 3 }, (_, i) => [`n${i}`, { node_id: `n${i}`, status: "awaiting_user", set_aside: i < asideNodes }]),
  );
  return {
    run_id: "r1",
    status: "awaiting_user",
    nodes,
    ...(setAside ? { set_aside: { since: SINCE, runner_name: "aws-1", phase: "set_aside", ...setAside } } : {}),
  } as unknown as RunState;
}

const line = () => screen.getByTestId("run-set-aside-line");

describe("the line above the canvas of a Run set aside", () => {
  it("says since when and how many nodes await you, in the skipped tone", () => {
    render(<SetAsideLine run={run({}, 2)} />);
    expect(line()).toHaveTextContent(`Set aside since ${clockOf(SINCE)} · 2 nodes await you · it takes no place; an answer resumes it`);
    expect(line()).toHaveAttribute("data-st", "skipped");
    expect(line()).toHaveClass("cv-line");
  });

  it("says where it resumes, in the running tone, a spinner turning", () => {
    render(<SetAsideLine run={run({ phase: "resuming", resuming_on: "aws-1" })} />);
    expect(line()).toHaveTextContent("Resuming on aws-1…");
    expect(line()).toHaveAttribute("data-st", "running");
    expect(line().querySelector("svg")).toHaveClass("d-spin");
  });

  it("says its place in line while it waits for a Runner", () => {
    render(
      <SetAsideLine run={run({ phase: "waiting", queue_rank: 1, answers: [{ node_id: "n0", iter: 1, text: "ok" }] })} />,
    );
    expect(line()).toHaveTextContent("Waiting for a Runner to resume · 1st in line · your answer is kept");
    expect(line()).toHaveAttribute("data-st", "skipped");
  });

  it("is absent on a Run on its Runner, and without a Run", () => {
    render(
      <>
        <SetAsideLine run={run()} />
        <SetAsideLine run={null} />
      </>,
    );
    expect(screen.queryByTestId("run-set-aside-line")).toBeNull();
  });
});
