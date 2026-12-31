import { describe, expect, it } from "vitest";
import { runAgentOf, shownAgentChoice } from "./runAgent";
import type { AgentProfile } from "../../shared/generated/AgentProfile";
import type { InheritedChain } from "../../settings/model/agentProfiles";

const inherited: InheritedChain = {
  combination: { harness: "claude", model: null, effort: null },
  tier: "instance",
  actorDeleted: false,
};
const profiles = [{ id: "cheap", name: "cheap", harness: "opencode" }] as unknown as AgentProfile[];

describe("runAgentOf (CORE-431)", () => {
  it("resolves « Inherit » to the harness the Run inherits", () => {
    expect(runAgentOf({ mode: "inherit" }, "", profiles, inherited, true)).toBe("claude");
    expect(runAgentOf(undefined, "", profiles, inherited, true)).toBe("claude");
  });

  it("takes the bare harness an edited Trigger round-trips over the inherited one", () => {
    expect(runAgentOf({ mode: "inherit" }, " copilot ", profiles, inherited, true)).toBe("copilot");
  });

  it("names the harness of a custom choice, and of a profile", () => {
    expect(runAgentOf({ mode: "custom", harness: " pi " }, "", profiles, inherited, true)).toBe("pi");
    expect(runAgentOf({ mode: "profile", profile_id: "cheap" }, "", profiles, inherited, true)).toBe("opencode");
  });

  it("cannot tell what « Inherit » resolves to before the profiles and settings are read", () => {
    expect(runAgentOf({ mode: "inherit" }, "", [], inherited, false)).toBeNull();
    expect(runAgentOf({ mode: "inherit" }, "pi", [], inherited, false)).toBe("pi");
  });

  it("cannot tell the harness of a profile the list does not hold", () => {
    expect(runAgentOf({ mode: "profile", profile_id: "gone" }, "", profiles, inherited, true)).toBeNull();
  });

  it("falls back to the inherited harness for a blank custom choice", () => {
    expect(runAgentOf({ mode: "custom", harness: "  " }, "", profiles, inherited, true)).toBe("claude");
  });
});

describe("shownAgentChoice (CORE-657)", () => {
  it.each([{ mode: "inherit" } as const, null, undefined])(
    "shows the bare harness a Trigger stores as a custom combination (choice: %o)",
    (choice) => {
      expect(shownAgentChoice(choice, " opencode ", {})).toEqual({
        mode: "custom",
        harness: "opencode",
        model: null,
        effort: null,
      });
      expect(shownAgentChoice(choice, "opencode", undefined)).toMatchObject({ harness: "opencode", model: null });
    },
  );

  it("names the instance's default model for that harness, the one it is launched with", () => {
    const models = { opencode: "openai/gpt-demo", claude: "opus" };
    expect(shownAgentChoice({ mode: "inherit" }, "opencode", models)).toEqual({
      mode: "custom",
      harness: "opencode",
      model: "openai/gpt-demo",
      effort: null,
    });
  });

  it.each([
    { mode: "profile", profile_id: "cheap" } as const,
    { mode: "custom", harness: "claude", model: "opus", effort: "high" } as const,
  ])("leaves an explicit choice as is: it wins over the bare harness ($mode)", (choice) => {
    expect(shownAgentChoice(choice, "opencode", { opencode: "openai/gpt-demo" })).toBe(choice);
  });

  it.each(["", "  "])("inherits without a bare harness (%j)", (harness) => {
    expect(shownAgentChoice({ mode: "inherit" }, harness, {})).toEqual({ mode: "inherit" });
    expect(shownAgentChoice(null, harness, {})).toEqual({ mode: "inherit" });
  });
});
