import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { SupportStatusResponse } from "../../../shared/generated/SupportStatusResponse";
import { asideSupportAgent, liveSupportAgent, noSupportAgent as closed, preparingSupportAgent } from "../../../test/fixtures/supportStatus";
import SupportAgentEntry from "./SupportAgentEntry";
import { useSupportAgent } from "../../store/supportAgentStore";

const live: SupportStatusResponse = {
  ...liveSupportAgent,
  agent: { ...liveSupportAgent.agent!, opened_at: "2027-01-15T08:00:00.000Z" },
  last_output_at: "2027-01-15T08:00:05.000Z",
};

beforeEach(() => {
  useSupportAgent.setState({ status: null, dialog: null, opening: null, asking: [], expanded: false, pending: false, stillThere: null, seenAnswer: null, collapsedAt: 0 });
});

describe("the support agent's entry in the status bar", () => {
  it("without an agent: « ? », which opens the window", () => {
    useSupportAgent.setState({ status: closed });
    render(<SupportAgentEntry />);
    const entry = screen.getByTestId("support-agent-entry");
    expect(entry).toHaveAttribute("aria-label", "Ask the support agent");
    expect(entry).toHaveAttribute("data-state", "none");
    expect(entry.querySelector("svg.lucide-circle-question-mark, svg.lucide-circle-help")).not.toBeNull();
    fireEvent.click(entry);
    expect(useSupportAgent.getState().dialog).toEqual({ question: "" });
    expect(useSupportAgent.getState().expanded).toBe(false);
  });

  it("with an agent: its harness's logo, which brings its terminal back", () => {
    useSupportAgent.setState({ status: live });
    render(<SupportAgentEntry />);
    const entry = screen.getByTestId("support-agent-entry");
    expect(entry).toHaveAttribute("aria-label", "Support agent");
    expect(entry.querySelector('[data-harness-logo="claude"]')).not.toBeNull();
    expect(screen.queryByTestId("support-agent-unread")).toBeNull();
    fireEvent.click(entry);
    expect(useSupportAgent.getState().expanded).toBe(true);
    expect(useSupportAgent.getState().dialog).toBeNull();
  });

  it("an answer since the minimize: an amber dot, and the tooltip says it", () => {
    useSupportAgent.setState({ status: live, seenAnswer: "2027-01-15T08:00:01.000Z" });
    render(<SupportAgentEntry />);
    expect(screen.getByTestId("support-agent-unread")).toBeInTheDocument();
    expect(screen.getByTestId("support-agent-entry")).toHaveAttribute("aria-label", "Support agent: new answer");
    act(() => useSupportAgent.getState().expand());
    expect(screen.queryByTestId("support-agent-unread")).toBeNull();
  });

  it("a ring while it is opened, prepared or resumed, which brings its window back", () => {
    useSupportAgent.setState({ status: closed, opening: { agent: { harness: "claude", model: null }, runner: null, question: "" } });
    render(<SupportAgentEntry />);
    const entry = screen.getByTestId("support-agent-entry");
    const spins = () => entry.querySelector("svg.d-spin") !== null && entry.querySelector("[data-harness-logo]") === null;
    expect(spins()).toBe(true);
    expect(entry).toHaveAttribute("aria-label", "Support agent: preparing");
    fireEvent.click(entry);
    expect(useSupportAgent.getState()).toMatchObject({ expanded: true, dialog: null });
    act(() => useSupportAgent.setState({ opening: null, status: preparingSupportAgent }));
    expect(spins()).toBe(true);
    act(() => useSupportAgent.setState({ status: { ...asideSupportAgent, set_aside: { ...asideSupportAgent.set_aside!, resuming: true } } }));
    expect(spins()).toBe(true);
    expect(entry).toHaveAttribute("aria-label", "Support agent: resuming");
  });

  it("a moon on the logo of the one set aside", () => {
    useSupportAgent.setState({ status: live });
    render(<SupportAgentEntry />);
    expect(screen.queryByTestId("support-agent-moon")).toBeNull();
    act(() => useSupportAgent.setState({ status: asideSupportAgent }));
    const entry = screen.getByTestId("support-agent-entry");
    expect(entry.querySelector('[data-harness-logo="claude"]')).not.toBeNull();
    expect(screen.getByTestId("support-agent-moon")).toBeInTheDocument();
    expect(entry).toHaveAttribute("aria-label", "Support agent: set aside");
  });
});
