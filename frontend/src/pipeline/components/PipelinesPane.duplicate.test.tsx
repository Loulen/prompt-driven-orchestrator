import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { duplicatePipeline } from "../api/pipelines";
import { askCenter } from "../store/centerAsk";
import { useEditStore } from "../store/editStore";
import PipelinesPane from "./PipelinesPane";

vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  askAuthorization: vi.fn(async (questions: unknown[]) => questions.map(() => ({ decision: "allow" }))),
}));
vi.mock("../api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  duplicatePipeline: vi.fn(),
}));

it.each([
  ["opens the copy", () => {}, 1],
  ["leaves the center to what was opened while the copy was made (CORE-706)", () => askCenter("other"), 0],
])("%s", async (_what, meanwhile, opened) => {
  let answer!: () => void;
  vi.mocked(duplicatePipeline).mockReturnValue(
    new Promise((resolve) => (answer = () => resolve({ id: "copy" } as never))),
  );
  const openPipeline = vi.fn().mockResolvedValue(undefined);
  useEditStore.setState({
    pipelines: [{ id: "solo", name: "solo", scope: "instance" } as unknown as PipelineListEntry],
    openPipeline,
    loadPipelines: async () => {},
  });
  render(<PipelinesPane />);
  await act(async () => {});
  fireEvent.click(screen.getByTestId("library-duplicate-button"));
  meanwhile();
  await act(async () => answer());
  expect(openPipeline).toHaveBeenCalledTimes(opened);
});
