import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import ImportWorkflowModal from "./ImportWorkflowModal";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../../test/modalFrame";

describe("ImportWorkflowModal", () => {
  it("names its Claude Code tab in English word order", () => {
    render(<ImportWorkflowModal onClose={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Claude Code workflow" })).toBeInTheDocument();
    expect(screen.queryByText("Workflow Claude Code")).not.toBeInTheDocument();
  });
});

describe("the cadre de modale (CORE-419)", () => {
  forgetModalFrames();

  it("wears the frame, with its own memory", () => {
    render(<ImportWorkflowModal onClose={vi.fn()} />);
    const dialog = screen.getByTestId("import-workflow-modal");
    expectModalFrame(dialog, "m");
    expectRememberedAs(dialog, "import-workflow");
  });
});
