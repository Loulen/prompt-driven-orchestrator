import { describe, expect, it } from "vitest";
import { runAgentOf } from "./runAgent";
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
