import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { ThreadSection } from "../../model/threadSections";
import { SectionSeparator } from "./NodeSection";

const section: ThreadSection = {
  key: "impl/1",
  nodeId: "impl",
  name: "Implement",
  nodeType: "agent",
  iter: 1,
  status: "completed",
  startedAt: "2026-01-01T00:00:00.000Z",
  completedAt: "2026-01-01T00:00:30.673Z",
  interactive: false,
  live: false,
};

describe("SectionSeparator", () => {
  it("rounds a finished iteration's duration to the second, as the node panel does", () => {
    render(<SectionSeparator section={section} runStatus="completed" />);
    expect(screen.getByTestId("chat-node-meta")).toHaveTextContent(/31s$/);
  });
});
