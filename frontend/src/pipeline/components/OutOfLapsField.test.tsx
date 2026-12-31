import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import RegionInspector from "./RegionInspector";
import { loopPipeline } from "../model/loopDecision.fixture";
import { outOfLapsTarget } from "../model/outOfLaps";
import type { EditorPipelineDef } from "../model/pipeline";
import { useEditStore } from "../store/editStore";

const LOOP = "review-loop";

function openPanel(pipeline: EditorPipelineDef, locked = false) {
  useEditStore.setState({
    openTabs: [{ id: "p", scope: "repo", pipeline, prompts: {}, diagnostics: [], dirty: false, externalDirty: false }],
    activeTabId: "p",
    history: {},
    selection: { kind: "region", id: null, regionId: LOOP },
  });
  render(<RegionInspector locked={locked} />);
}
const menu = () => screen.getByRole("button", { name: "Out of laps" });
const target = () => outOfLapsTarget(useEditStore.getState().openTabs[0].pipeline, LOOP);

beforeEach(() => useEditStore.setState({ openTabs: [], activeTabId: null }));

describe("« Out of laps » in the panel of a loop", () => {
  it("waits for me by default, then lists the nodes outside the loop and End", () => {
    openPanel(loopPipeline());
    expect(menu()).toHaveTextContent("Wait for me");
    fireEvent.click(menu());
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Wait for me", "Go to Ship", "Go to Ask a person", "Go to Docs", "Go to End",
    ]);
  });

  it("writes the edge, moves it and removes it", () => {
    openPanel(loopPipeline());
    for (const [option, expected] of [["Go to Ask a person", "ask"], ["Go to Ship", "ship"], ["Wait for me", null]] as const) {
      fireEvent.click(menu());
      fireEvent.click(screen.getByRole("option", { name: option }));
      expect(target()).toBe(expected);
      expect(menu()).toHaveTextContent(option);
    }
  });

  it("works with the keyboard alone", () => {
    openPanel(loopPipeline());
    menu().focus();
    for (const key of ["Enter", "ArrowDown", "ArrowDown", "Enter"]) fireEvent.keyDown(menu(), { key });
    expect(target()).toBe("ask");
    expect(menu()).toHaveFocus();
  });

  it("follows the edge changed elsewhere", () => {
    openPanel(loopPipeline());
    act(() => useEditStore.getState().setOutOfLaps(LOOP, "end"));
    expect(menu()).toHaveTextContent("Go to End");
    act(() => useEditStore.getState().undo());
    expect(menu()).toHaveTextContent("Wait for me");
  });

  it("greys a node that runs on demand, with why", () => {
    const pipeline = loopPipeline();
    pipeline.nodes.find((n) => n.id === "docs")!.on_demand = true;
    openPanel(pipeline);
    fireEvent.click(menu());
    const docs = screen.getByRole("option", { name: "Go to Docs" });
    expect(docs).toHaveAttribute("aria-disabled", "true");
    expect(docs).toHaveAttribute("title", expect.stringContaining("runs on demand"));
  });

  it("greys a node before the loop, with why", () => {
    const pipeline = loopPipeline();
    pipeline.edges.push({ source: { node: "docs", port: "out" }, target: { node: "coder", port: "in" } });
    openPanel(pipeline);
    fireEvent.click(menu());
    const docs = screen.getByRole("option", { name: "Go to Docs" });
    expect(docs).toHaveAttribute("aria-disabled", "true");
    expect(docs).toHaveAttribute("title", expect.stringContaining("no lap left"));
  });

  it("tells two nodes of the same name apart", () => {
    const pipeline = loopPipeline();
    pipeline.nodes.find((n) => n.id === "docs")!.name = "Ship";
    openPanel(pipeline);
    fireEvent.click(menu());
    expect(screen.getAllByRole("option", { name: /Go to Ship/ }).map((o) => o.textContent)).toEqual([
      "Go to Shipship", "Go to Shipdocs",
    ]);
  });

  it("is there for a loop of one node, not for a collection", () => {
    const pipeline = loopPipeline();
    pipeline.loops = [{ id: LOOP, kind: "bounded", members: ["tester"], max_iter: 2 }];
    openPanel(pipeline);
    expect(menu()).toBeInTheDocument();
    act(() => useEditStore.setState((s) => ({
      openTabs: [{ ...s.openTabs[0], pipeline: { ...pipeline, loops: [{ id: LOOP, kind: "collection", members: ["tester"], over: "items" }] } }],
    })));
    expect(screen.queryByRole("button", { name: "Out of laps" })).toBeNull();
  });

  it("is read on a Run that is followed", () => {
    openPanel(loopPipeline(), true);
    expect(menu()).toBeDisabled();
  });
});
