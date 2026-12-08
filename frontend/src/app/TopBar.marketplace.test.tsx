/** The Marketplace's icon in the top bar: before Stats, counting the updates, a toggle. */
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import TopBar from "./TopBar";

function renderBar(props: Partial<React.ComponentProps<typeof TopBar>> = {}) {
  const onOpenMarketplace = vi.fn();
  render(<TopBar onOpenSettings={vi.fn()} onOpenStats={vi.fn()} onOpenMarketplace={onOpenMarketplace} {...props} />);
  return { onOpenMarketplace };
}

describe("the Marketplace icon", () => {
  it("sits right before Stats and opens the Marketplace", () => {
    const { onOpenMarketplace } = renderBar();
    const store = screen.getByTestId("open-marketplace");
    const stats = screen.getByTestId("open-stats");
    expect(store.compareDocumentPosition(stats) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(store.parentElement?.parentElement).toBe(stats.parentElement?.parentElement);
    fireEvent.click(store);
    expect(onOpenMarketplace).toHaveBeenCalledOnce();
  });

  it("counts the installed extensions that have an update", () => {
    renderBar({ marketplaceBadge: 2 });
    expect(screen.getByTestId("open-marketplace")).toHaveTextContent("2");
  });

  it("shows no count without an update, and is selected while the surface is open", () => {
    renderBar({ marketplaceBadge: 0, marketplaceOpen: true });
    expect(screen.getByTestId("open-marketplace")).not.toHaveTextContent(/\d/);
    expect(screen.getByTestId("open-marketplace")).toHaveAttribute("aria-pressed", "true");
  });

  it("is absent when the host gives no opener", () => {
    render(<TopBar onOpenSettings={vi.fn()} onOpenStats={vi.fn()} />);
    expect(screen.queryByTestId("open-marketplace")).not.toBeInTheDocument();
  });
});
