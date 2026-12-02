import { describe, expect, it } from "vitest";
import { inheritedAgentText } from "./inheritedAgent";

const cheap = { harness: "claude", model: "claude-haiku-5-5", effort: "high" };

describe("inheritedAgentText (CORE-381)", () => {
  it("names the Défaut of the Actor, inherited, with its help line", () => {
    const text = inheritedAgentText({ combination: cheap, tier: "actor", profileName: "cheap", actorDeleted: false }, "Acogni");
    expect(text.summary).toBe("cheap (your default)");
    expect(text.help).toBe(
      "Inherits cheap from your default; the Project sets none. Choose a profile to override it for this Run only.",
    );
    expect(text.warn).toBe(false);
    expect(text.title).toContain("You: cheap");
  });

  it("names the Projet when it wins", () => {
    const text = inheritedAgentText(
      { combination: cheap, tier: "project", profileName: "all_purpose", actorDeleted: false },
      "Acogni",
    );
    expect(text.summary).toBe("all_purpose (project)");
    expect(text.help).toContain("from the Project Acogni");
    expect(text.title).toContain("Project: all_purpose");
    expect(text.title).toContain("You: none");
  });

  it("still names the Défaut of the Actor in the chain when the Projet wins (CORE-381 FP)", () => {
    const text = inheritedAgentText(
      { combination: cheap, tier: "project", profileName: "all_purpose", actorDeleted: false, actorProfileName: "cheap" },
      "Acogni",
    );
    expect(text.title).toContain("You: cheap (the Project wins)");
  });

  it("warns when the Défaut's profile was deleted, the instance applying", () => {
    const text = inheritedAgentText({ combination: cheap, tier: "instance", actorDeleted: true }, null);
    expect(text.summary).toBeUndefined();
    expect(text.warn).toBe(true);
    expect(text.help).toContain("Your default profile was deleted: the instance applies");
  });

  it("says nothing more than today without a Défaut", () => {
    const text = inheritedAgentText({ combination: cheap, tier: "instance", actorDeleted: false }, null);
    expect(text.summary).toBeUndefined();
    expect(text.help).toBeUndefined();
  });
});
