/** CORE-773: the focus after the rename of a Pipeline, whose row changes with its id. */
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { useSelectionStore } from "../../stores/selectionStore";
import { fetchPipelines, renamePipeline } from "../api/pipelines";
import { useEditStore } from "../store/editStore";
import PipelinesPane from "./PipelinesPane";

vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  askAuthorization: vi.fn(async (questions: unknown[]) => questions.map(() => ({ decision: "allow" }))),
}));
vi.mock("../api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchPipelines: vi.fn(),
  renamePipeline: vi.fn(),
}));

const pipeline = (id: string) => ({ id, name: id, scope: "library" }) as unknown as PipelineListEntry;
const row = (id: string) => screen.getByTestId(`library-row-${id}`);

let answer: () => void;
beforeEach(() => {
  vi.clearAllMocks();
  useSelectionStore.getState().clearAll();
  useEditStore.setState({ pipelines: [pipeline("one"), pipeline("two")], pipelinesRefused: null });
  // The daemon moves the file: the Pipeline has another id, and another place in the list.
  vi.mocked(fetchPipelines).mockResolvedValue([pipeline("two"), pipeline("uno")]);
  vi.mocked(renamePipeline).mockImplementation(
    () => new Promise((resolve) => (answer = () => resolve({ ok: true, id: "uno", name: "uno", renamed: true }))),
  );
});

async function typeName() {
  render(<PipelinesPane />);
  act(() => row("one").focus());
  await userEvent.keyboard("{F2}");
  expect(screen.getByTestId("library-rename-input")).toHaveFocus();
  await userEvent.clear(screen.getByTestId("library-rename-input"));
  await userEvent.keyboard("uno");
}

it("Enter gives it back to the row, then to the row of the renamed Pipeline", async () => {
  await typeName();
  await userEvent.keyboard("{Enter}");
  expect(row("one")).toHaveFocus();
  answer();
  await waitFor(() => expect(row("uno")).toHaveFocus());
  expect(renamePipeline).toHaveBeenCalledTimes(1);
  await userEvent.keyboard("{F2}");
  expect(screen.getByTestId("library-rename-input")).toHaveValue("uno");
});

it("a refused rename leaves it on the row", async () => {
  vi.mocked(renamePipeline).mockRejectedValue(new Error("taken"));
  await typeName();
  await userEvent.keyboard("{Enter}");
  expect(row("one")).toHaveFocus();
});

it("Escape renames nothing and gives it back to the row", async () => {
  await typeName();
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByTestId("library-rename-input")).toBeNull();
  expect(row("one")).toHaveFocus();
  expect(renamePipeline).not.toHaveBeenCalled();
});

it("a click elsewhere renames too, and keeps the focus where it was made", async () => {
  await typeName();
  const button = screen.getByTestId("new-pipeline-button");
  // The press alone: the click would open its dialog.
  await userEvent.pointer({ keys: "[MouseLeft>]", target: button });
  answer();
  await waitFor(() => expect(row("uno")).toBeInTheDocument());
  expect(button).toHaveFocus();
  expect(renamePipeline).toHaveBeenCalledTimes(1);
});

it("a press made while the daemon answers keeps the focus too", async () => {
  await typeName();
  await userEvent.keyboard("{Enter}");
  const button = screen.getByTestId("new-pipeline-button");
  await userEvent.pointer({ keys: "[MouseLeft>]", target: button });
  answer();
  await waitFor(() => expect(row("uno")).toBeInTheDocument());
  expect(button).toHaveFocus();
});
