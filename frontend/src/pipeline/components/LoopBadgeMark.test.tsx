/** CORE-753: a loop of one node has no frame, its badge opens its panel. */
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { useEditStore } from "../store/editStore";
import { LoopBadgeMark } from "./LoopBadgeMark";

beforeEach(() => useEditStore.setState({ selection: { kind: "none", id: null } }));

it("opens the loop's panel, and tells the canvas not to select the node", () => {
  const onCard = vi.fn((e: React.MouseEvent) => e.defaultPrevented);
  render(
    <div onClick={onCard}>
      <LoopBadgeMark badge={{ text: "↻ 1/2", kind: "bounded", regionId: "solo" }} marks={{}} />
    </div>,
  );
  fireEvent.click(screen.getByTestId("loop-badge"));
  expect(useEditStore.getState().selection).toMatchObject({ kind: "region", regionId: "solo" });
  expect(onCard).toHaveReturnedWith(true);
});

it("is plain text on a collection", () => {
  render(<LoopBadgeMark badge={{ text: "⇉ 2/3", kind: "collection" }} marks={{}} />);
  expect(screen.getByTestId("collection-badge").tagName).toBe("SPAN");
});
