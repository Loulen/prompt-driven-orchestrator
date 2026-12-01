import { render, screen } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import type { ReactNode } from "react";
import type { RunState } from "../../shared/generated/RunState";

// One extension action at `run/toolbar`, rendered with whatever the toolbar
// puts before it.
vi.mock("../../shared/extensions/ExtensionActions", () => ({
  ExtensionActionButtons: ({ location, before }: { location: string; before?: ReactNode }) =>
    location === "run/toolbar" ? (
      <>
        {before}
        <button data-testid="ext-ide">IDE lite</button>
      </>
    ) : null,
}));

const { default: EditToolbar } = await import("./EditToolbar");

const run = { run_id: "r1", pipeline_name: "p", status: "running" } as unknown as RunState;

/** The toolbar's separators and buttons, in document order: `sep` or their test id. */
function sequence(container: HTMLElement): string[] {
  return [...container.querySelectorAll(".cv-tb__sep, [data-testid]")].map((el) =>
    el.classList.contains("cv-tb__sep") ? "sep" : el.getAttribute("data-testid")!,
  );
}

describe("EditToolbar · run/toolbar actions (IIP-2)", () => {
  it("open the Review group, after the view group's separator, with no separator of their own", () => {
    const { container } = render(
      <EditToolbar
        onAddNode={vi.fn()}
        onAddNote={vi.fn()}
        onAddNodeFromYaml={vi.fn()}
        libraryEntries={[]}
        onLibraryDelete={vi.fn()}
        readOnly
        run={run}
        view={{ fit: vi.fn(), zoomIn: vi.fn(), zoomOut: vi.fn() }}
        reviewHref="/runs/r1/review"
        reviewTitle="Review"
        onToggleInfo={vi.fn()}
      />,
    );
    expect(screen.getByTestId("ext-ide")).toBeInTheDocument();
    const order = sequence(container);
    const ide = order.indexOf("ext-ide");
    expect(order.slice(ide - 2, ide + 2)).toEqual(["toolbar-zoom-out", "sep", "ext-ide", "toolbar-review"]);
  });
});
