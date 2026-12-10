/**
 * The Chat mode block of Settings › Appearance (CORE-489): « Show the brief in
 * the thread », off by default, and beside it a section of the thread on a
 * sample node, its brief shown when the switch is on.
 */
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../api/appearance", () => ({
  fetchAppearance: vi.fn().mockResolvedValue({ appearance: null }),
  saveAppearance: vi.fn(async (document: unknown) => ({ appearance: document })),
}));

const { resetAppearance } = await import("../../../hooks/useAppearance");
const { default: ChatModeBlock } = await import("./ChatModeBlock");

const preview = () => screen.getByTestId("appearance-preview-chat-mode");

beforeEach(() => {
  localStorage.clear();
  resetAppearance();
});
afterEach(() => resetAppearance());

describe("the Chat mode block", () => {
  it("hides the brief by default: its switch off, its preview a section without it", () => {
    render(<ChatModeBlock />);
    expect(within(screen.getByTestId("appearance-block-chat-mode")).getByText("Chat mode")).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Show the brief in the thread" })).not.toBeChecked();
    expect(within(preview()).queryByTestId("conversation-brief")).toBeNull();
    expect(within(preview()).getByText(/I am the Reviewer/)).toBeInTheDocument();
  });

  it("shows the brief in the preview once switched on, and marks the row changed", () => {
    render(<ChatModeBlock />);
    fireEvent.click(screen.getByRole("switch", { name: "Show the brief in the thread" }));
    expect(within(preview()).getByTestId("conversation-brief")).toBeInTheDocument();
    expect(screen.getByTestId("setting-row-chat-brief")).toHaveTextContent(/changed/i);
  });
});
