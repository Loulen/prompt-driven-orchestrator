/** CORE-772: the bulk delete of the Pipelines takes the focus, and gives it back to the ticked row. */
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { useSelectionStore } from "../../stores/selectionStore";
import { useEditStore } from "../store/editStore";
import PipelinesPane from "./PipelinesPane";

vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  askAuthorization: vi.fn(async (questions: unknown[]) => questions.map(() => ({ decision: "allow" }))),
}));

const pipeline = (id: string) => ({ id, name: id, scope: "library" }) as unknown as PipelineListEntry;

beforeEach(() => {
  useSelectionStore.getState().clearAll();
  useEditStore.setState({ pipelines: [pipeline("one"), pipeline("two")], pipelinesRefused: null });
});

it("Enter after Delete closes the dialog on Cancel, the row still ticked and focused", async () => {
  render(<PipelinesPane />);
  const mark = screen.getByRole("checkbox", { name: "Select one" });
  await userEvent.click(mark);
  await userEvent.keyboard("{Delete}");
  expect(screen.getByText("Delete 1 pipeline?")).toBeInTheDocument();
  expect(screen.getByTestId("bulk-cancel")).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(screen.queryByTestId("bulk-action-modal")).toBeNull();
  expect(mark).toHaveAttribute("aria-checked", "true");
  expect(mark).toHaveFocus();
});
