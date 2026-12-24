import { renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import type { OpenPipeline } from "../pipeline/store/editState";
import type { PageMount } from "../shared/generated/PageMount";
import type { RunState } from "../shared/generated/RunState";
import { usePageAuthorPane } from "./usePageAuthorPane";

const runTab = { id: "run:r1", scope: "run", runId: "r1" } as unknown as OpenPipeline;
const run = { run_id: "r1" } as unknown as RunState;
const page = (guide: PageMount["guide"] = null): PageMount => ({
  name: "grilling",
  directory: "/srv/grilling",
  run_id: "r1",
  node_id: "ask",
  created_at: "2026-12-21T10:00:00Z",
  owner: null,
  project_id: null,
  guide,
});

describe("a page its node of the Run shown mounted (CORE-628)", () => {
  beforeEach(() => useEditStore.getState().setSelection({ kind: "none", id: null }));

  it("keeps that node's panel, the node selected underneath", () => {
    const { result } = renderHook(() => usePageAuthorPane(page(), runTab, run));
    expect(result.current).toBe(true);
    expect(useEditStore.getState().selection).toMatchObject({ kind: "node", id: "ask" });
  });

  it("leaves the pane to the guide of a page that has one", () => {
    const { result } = renderHook(() => usePageAuthorPane(page([{ title: "Start", text: "Read this first", link: "#top" }]), runTab, run));
    expect(result.current).toBe(false);
    expect(useEditStore.getState().selection.kind).toBe("none");
  });

  it("changes nothing while another Run, or no page, is shown", () => {
    const other = { run_id: "r2" } as unknown as RunState;
    expect(renderHook(() => usePageAuthorPane(page(), runTab, other)).result.current).toBe(false);
    expect(renderHook(() => usePageAuthorPane(null, runTab, run)).result.current).toBe(false);
    expect(useEditStore.getState().selection.kind).toBe("none");
  });
});
