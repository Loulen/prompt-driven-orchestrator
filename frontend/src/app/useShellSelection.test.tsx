import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useShellSelection, type ShellSelectionSources } from "./useShellSelection";

const noop = () => {};

const sources = (editTab: OpenPipeline): ShellSelectionSources => ({
  editTab,
  shownPage: null,
  selectedTriggerId: null,
  triggerOpenedTabId: null,
  selectedRunId: null,
  setSelectedRunId: noop,
  setSelectedTriggerId: noop,
  setSelectedNodeId: noop,
  selectRun: noop,
  closeSurfaces: noop,
  openStats: noop,
  handleSelectRun: async () => {},
  setInfoPanelOpen: noop,
});

const deploy = { id: "deploy", scope: "instance" } as OpenPipeline;
const review = { id: "review", scope: "instance" } as OpenPipeline;

beforeEach(() => {
  vi.stubGlobal("fetch", vi.fn(async () => Response.json([])));
});

afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", "/");
});

describe("the Sélection the shell hands out", () => {
  it("is the same object until the tab in front changes, so what depends on it stays still", () => {
    const { result, rerender } = renderHook(useShellSelection, { initialProps: sources(deploy) });
    const first = result.current.selected;
    expect(first).toEqual({ kind: "pipeline", scope: "instance", id: "deploy" });

    rerender(sources(deploy));
    expect(result.current.selected).toBe(first);

    rerender(sources(review));
    expect(result.current.selected).toEqual({ kind: "pipeline", scope: "instance", id: "review" });
  });
});
