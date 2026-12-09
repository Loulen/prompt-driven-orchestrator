import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import SessionTools from "./SessionTools";

const base = { hasSelection: false, copyFeedback: null, onCopy: () => {}, onExpand: () => {} } as const;

async function tooltipOf(user: ReturnType<typeof userEvent.setup>) {
  await user.hover(screen.getByTestId("term-expand"));
  return (await screen.findByRole("tooltip")).textContent;
}

describe("SessionTools: the expand button's tooltip (CORE-425)", () => {
  it("ends with the Agrandir shortcut in both states", async () => {
    const user = userEvent.setup();
    const { rerender } = render(<SessionTools {...base} expanded={false} expandKbd="Ctrl+Shift+Enter" />);
    expect(await tooltipOf(user)).toBe("Expand terminal (Ctrl+Shift+Enter)");
    await user.unhover(screen.getByTestId("term-expand"));
    rerender(<SessionTools {...base} expanded expandKbd="Ctrl+Shift+Enter" />);
    // The shortcut replaces « Esc », which is the agent's in xterm.
    expect(await tooltipOf(user)).toBe("Collapse terminal (Ctrl+Shift+Enter)");
  });

  it("names the Conversation's full screen with the same shortcut", async () => {
    const user = userEvent.setup();
    render(
      <SessionTools
        {...base}
        expanded
        expandKbd="⌘⇧↩"
        expandLabels={{ expand: "Expand conversation", collapse: "Collapse conversation" }}
      />,
    );
    expect(await tooltipOf(user)).toBe("Collapse conversation (⌘⇧↩)");
  });

  it("keeps « Esc » on Collapse without a shortcut (the support agent's terminal)", async () => {
    const user = userEvent.setup();
    render(<SessionTools {...base} expanded />);
    expect(await tooltipOf(user)).toBe("Collapse terminal (Esc)");
  });
});
