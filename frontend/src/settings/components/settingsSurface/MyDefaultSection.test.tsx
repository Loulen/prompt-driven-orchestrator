import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import MyDefaultSection, { APPLIES_TO } from "./MyDefaultSection";
import { SETTINGS_CATEGORIES } from "../../model/settingsCategories";
import type { AgentProfile } from "../../../shared/generated/AgentProfile";

const SECTION = SETTINGS_CATEGORIES.flatMap((c) => c.sections).find((s) => s.id === "my-default")!;

// Settings › Agents › My default (CORE-381): the Défaut d'un Acteur, written at once.
const { fetchMock, saveMock } = vi.hoisted(() => ({ fetchMock: vi.fn(), saveMock: vi.fn() }));
vi.mock("../../api/agentDefault", () => ({
  fetchAgentDefault: () => fetchMock(),
  saveAgentDefault: (id: string | null) => saveMock(id),
}));

const profile = (id: string, model?: string, effort?: string) =>
  ({ id, name: id, harness: "claude", model, effort, created_at: "", updated_at: "" }) as AgentProfile;
const PROFILES = [profile("default"), profile("cheap", "claude-haiku-5-5", "high"), profile("all_purpose", "opus", "medium")];
const INSTANCE = { harness: "claude", model: null, effort: null };

beforeEach(() => {
  fetchMock.mockReset().mockResolvedValue({ profile_id: null });
  // The daemon keeps what was written: the next read answers it.
  saveMock.mockReset().mockImplementation((id: string | null) => {
    fetchMock.mockResolvedValue({ profile_id: id });
    return Promise.resolve({ profile_id: id });
  });
});

describe("Settings › Agents › My default", () => {
  it("is the Actor's own section, first of Agents, with what it applies to and the precedence", async () => {
    expect(SETTINGS_CATEGORIES.find((c) => c.id === "agents")!.sections[0].id).toBe("my-default");
    render(<MyDefaultSection section={SECTION} profiles={PROFILES} inherited={INSTANCE} />);
    await waitFor(() => expect(screen.getByRole("button", { name: "My default agent profile" })).not.toBeDisabled());
    expect(screen.getByTestId("settings-section-my-default-yours")).toHaveTextContent("Yours");
    expect(screen.getByRole("button", { name: "My default agent profile" })).toHaveTextContent("None · inherit the instance");
    expect(screen.getByTestId("setting-row-my-default-applies")).toHaveTextContent(APPLIES_TO);
    expect(screen.getByTestId("my-default-precedence")).toHaveTextContent("Instance<You<Project<Run<Node");
  });

  it("writes the chosen profile at once, and None clears it", async () => {
    render(<MyDefaultSection section={SECTION} profiles={PROFILES} inherited={INSTANCE} />);
    const trigger = await screen.findByRole("button", { name: "My default agent profile" });
    await waitFor(() => expect(trigger).not.toBeDisabled());
    fireEvent.click(trigger);
    fireEvent.click(within(screen.getByRole("listbox")).getByText("cheap"));
    await waitFor(() => expect(saveMock).toHaveBeenCalledWith("cheap"));
    await waitFor(() => expect(trigger).toHaveTextContent("cheap"));
    expect(trigger).toHaveTextContent("claude · claude-haiku-5-5 · high");
    fireEvent.click(trigger);
    fireEvent.click(within(screen.getByRole("listbox")).getByText("None · inherit the instance"));
    await waitFor(() => expect(saveMock).toHaveBeenLastCalledWith(null));
  });

  it("reads `deleted` alone when the chosen profile is gone, its detail on hover", async () => {
    fetchMock.mockResolvedValue({ profile_id: "gone" });
    render(<MyDefaultSection section={SECTION} profiles={PROFILES} inherited={INSTANCE} />);
    const trigger = await screen.findByRole("button", { name: "My default agent profile" });
    await waitFor(() => expect(trigger).toHaveTextContent("deleted"));
    expect(trigger.title).toContain("was deleted");
    expect(screen.getByTestId("my-default")).toHaveClass("set-mydef--deleted");
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
