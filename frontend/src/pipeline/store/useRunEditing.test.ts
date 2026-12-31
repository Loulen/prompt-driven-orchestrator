import { act, renderHook } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { fetchRunPipelineOverwritePreview } from "../../run/api/runPipeline";
import type { RunState } from "../../shared/generated/RunState";
import { askCenter } from "./centerAsk";
import type { OpenPipeline } from "./editState";
import { useEditStore } from "./editStore";
import { useRunEditing } from "./useRunEditing";

vi.mock("../../run/api/runPipeline", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRunPipelineOverwritePreview: vi.fn(),
}));

const openPipeline = vi.fn().mockResolvedValue(undefined);
let answer: () => void;

beforeEach(() => {
  openPipeline.mockClear();
  useEditStore.setState({ openPipeline });
  vi.mocked(fetchRunPipelineOverwritePreview).mockReturnValue(
    new Promise((resolve) => (answer = () => resolve({ pipeline_id: "source" } as never))),
  );
});

// CORE-706: the source is known only after a request.
it.each([
  ["opens the source of the Run", () => {}, 1],
  ["leaves the center to what was opened while the source was looked up", () => askCenter("other"), 0],
])("%s", async (_what, meanwhile, opened) => {
  const tab = { id: "__run__r1", scope: "run", runId: "r1", pipeline: { nodes: [], edges: [] } } as unknown as OpenPipeline;
  const run = { run_id: "r1", status: "running" } as RunState;
  const { result } = renderHook(() => useRunEditing(tab, run));
  act(() => void result.current.runEdit!.onEditSource());
  meanwhile();
  await act(async () => answer());
  expect(openPipeline).toHaveBeenCalledTimes(opened);
});
