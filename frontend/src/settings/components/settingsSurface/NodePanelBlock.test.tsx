/**
 * The Node panel block of Settings › Appearance (CORE-363): which mode a
 * node's panel opens on, one row under the block's title, and beside it the
 * panel on a sample node in that mode.
 */
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../api/appearance", () => ({
  fetchAppearance: vi.fn().mockResolvedValue({ appearance: null }),
  saveAppearance: vi.fn(async (document: unknown) => ({ appearance: document })),
}));

const { resetAppearance } = await import("../../../hooks/useAppearance");
const { default: NodePanelBlock } = await import("./NodePanelBlock");

const preview = () => screen.getByTestId("appearance-preview-node-panel");

beforeEach(() => {
  localStorage.clear();
  resetAppearance();
});
afterEach(() => resetAppearance());

describe("the Node panel block", () => {
  it("names its row apart from its title, and previews the Conversation by default", () => {
    render(<NodePanelBlock />);
    const block = screen.getByTestId("appearance-block-node-panel");
    expect(within(screen.getByTestId("setting-row-node-panel")).getByText("Opens on")).toBeInTheDocument();
    expect(within(block).getAllByText("Node panel")).toHaveLength(1);
    expect(preview()).toHaveAttribute("data-mode", "conversation");
    expect(within(preview()).getByTestId("conversation-brief")).toBeInTheDocument();
    expect(within(preview()).getAllByTestId("conversation-message-agent")).toHaveLength(1);
  });

  it("previews the terminal once the Terminal is chosen", () => {
    render(<NodePanelBlock />);
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Opens on" })).getByRole("radio", { name: /Terminal/ }));
    expect(preview()).toHaveAttribute("data-mode", "terminal");
    expect(within(preview()).queryByTestId("conversation-brief")).toBeNull();
  });
});
