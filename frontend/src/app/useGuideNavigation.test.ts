import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import type { GuideTarget } from "../platform/model/mountedPage";
import { useNodeLinkFocus } from "../run/store/nodeLinkFocus";
import { useGuideNavigation } from "./useGuideNavigation";

const tabOf = (runId: string) => ({ id: `__run__${runId}`, scope: "run", runId }) as OpenPipeline;
const none = { kind: "none" as const, id: null };
const node: GuideTarget = { kind: "node", runId: "r1", nodeId: "work", iter: 2 };
const artifact: GuideTarget = { kind: "artifact", runId: "r1", nodeId: "work", port: "out" };

/** Follow `target` from a guide, the center ending on the Run `shown`. */
async function followTo(target: GuideTarget, shown: string) {
  const { result } = renderHook(() =>
    useGuideNavigation([], async () => {
      useEditStore.setState({ openTabs: [tabOf("r1"), tabOf("r2")], activeTabId: `__run__${shown}`, selection: none });
    }),
  );
  await act(async () => result.current.openInPdo(target));
}

beforeEach(() => {
  useEditStore.setState({ openTabs: [], activeTabId: null, selection: none });
  useNodeLinkFocus.setState(useNodeLinkFocus.getInitialState());
});

describe("a guide's link toward a node or an artifact", () => {
  it.each([node, artifact])("selects the node once its Run is shown", async (target) => {
    await followTo(target, "r1");
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "work" });
  });

  // CORE-706: the Run was given up while it opened.
  it.each([node, artifact])("selects nothing on what was opened after it", async (target) => {
    const focus = useNodeLinkFocus.getState();
    await followTo(target, "r2");
    expect(useEditStore.getState().selection).toEqual(none);
    expect(useNodeLinkFocus.getState()).toEqual(focus);
  });
});
