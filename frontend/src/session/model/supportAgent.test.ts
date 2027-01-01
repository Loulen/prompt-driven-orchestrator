import { describe, expect, it } from "vitest";
import type { AgentProfile } from "../../shared/generated/AgentProfile";
import type { HarnessCatalog, HarnessOption } from "../../harness/model/catalog";
import {
  agentTag,
  answerSeenKey,
  asideLine,
  choiceCombination,
  choiceLabel,
  countdown,
  hasNewAnswer,
  idleDelay,
  enterNote,
  initialChoice,
  installedCatalog,
  isRunnable,
  offeredCatalog,
  pipelineDoctorQuestion,
  refusalBanner,
  runnableProfiles,
} from "./supportAgent";

const harness = (name: string, installed: boolean): HarnessOption => ({
  name,
  installed,
  models: [],
  modelContexts: {},
  efforts: [],
  hasEffort: true,
  version: null,
});
const catalog: HarnessCatalog = {
  builtin: [harness("claude", true), harness("copilot", false)],
  descriptors: [harness("pi", true)],
};
const profile = (id: string, name: string, h: string, model?: string): AgentProfile =>
  ({ id, name, harness: h, model, created_at: "", updated_at: "" }) as AgentProfile;
const profiles = [profile("default", "Default", "claude"), profile("gpt", "Copilot GPT", "copilot", "gpt-5.1"), profile("deep", "Deep", "claude", "opus")];

describe("support agent choices", () => {
  it("leaves out the harnesses not installed and their profiles", () => {
    expect(installedCatalog(catalog).builtin.map((h) => h.name)).toEqual(["claude"]);
    expect(installedCatalog(catalog).descriptors.map((h) => h.name)).toEqual(["pi"]);
    expect(runnableProfiles(profiles, catalog).map((p) => p.id)).toEqual(["default", "deep"]);
    expect(isRunnable({ mode: "profile", profile_id: "gpt" }, profiles, catalog)).toBe(false);
    expect(isRunnable({ mode: "custom", harness: "pi" }, profiles, catalog)).toBe(true);
    expect(isRunnable({ mode: "inherit" }, profiles, catalog)).toBe(false);
  });

  it("opens on the last choice while it runs here, else the Default profile", () => {
    const deep = { mode: "profile", profile_id: "deep" } as const;
    expect(initialChoice(deep, profiles, catalog)).toEqual(deep);
    expect(initialChoice({ mode: "profile", profile_id: "gpt" }, profiles, catalog)).toEqual({ mode: "profile", profile_id: "default" });
    expect(initialChoice(null, [profile("gpt", "GPT", "copilot")], catalog)).toEqual({ mode: "custom", harness: "claude", model: null, effort: null });
    expect(initialChoice(null, [], { builtin: [harness("claude", false)], descriptors: [] })).toBeNull();
  });

  it("without a last choice, opens on the Défaut of the Actor while it runs here (CORE-381 FP)", () => {
    expect(initialChoice(null, profiles, catalog, "deep")).toEqual({ mode: "profile", profile_id: "deep" });
    // The last choice still comes first; a Défaut that cannot run here falls to the Default profile.
    const custom = { mode: "custom", harness: "pi" } as const;
    expect(initialChoice(custom, profiles, catalog, "deep")).toEqual(custom);
    expect(initialChoice(null, profiles, catalog, "gpt")).toEqual({ mode: "profile", profile_id: "default" });
  });

  it("names what Enter opens: the last choice, the Défaut of the Actor, or the agent shown (CORE-381 FP)", () => {
    const deep = { mode: "profile", profile_id: "deep" } as const;
    expect(enterNote(deep, profiles, catalog, null, false)).toBe("Enter: open with the last choice");
    expect(enterNote(null, profiles, catalog, "deep", false)).toBe("Enter: open with your default agent");
    // A Défaut that cannot run here, or none: the window opens on another agent.
    expect(enterNote(null, profiles, catalog, "gpt", false)).toBe("Enter: open with the agent shown");
    expect(enterNote(null, profiles, catalog, null, false)).toBe("Enter: open with the agent shown");
    // Once the operator picks, Enter opens their pick.
    expect(enterNote(deep, profiles, catalog, "deep", true)).toBe("Enter: open with the agent shown");
  });

  it("names a choice and reads its combination", () => {
    expect(choiceLabel({ mode: "profile", profile_id: "deep" }, profiles)).toBe("Deep");
    expect(choiceLabel({ mode: "custom", harness: "pi" }, profiles)).toBe("pi");
    expect(choiceCombination({ mode: "profile", profile_id: "deep" }, profiles)).toEqual({ harness: "claude", model: "opus", effort: null });
    expect(agentTag({ harness: "claude", model: null })).toBe("claude · default model");
    expect(agentTag({ harness: "claude", model: "opus" })).toBe("claude · opus");
  });
});

describe("the support agent's idleness and answers", () => {
  it("says the idle delay in minutes when whole, else in seconds", () => {
    expect(idleDelay(1800)).toBe("30 min");
    expect(idleDelay(60)).toBe("1 min");
    expect(idleDelay(90)).toBe("90 s");
    expect(idleDelay(1)).toBe("1 s");
  });

  it("counts down from 0:60 and never below 0:00", () => {
    expect(countdown(60_000)).toBe("0:60");
    expect(countdown(59_001)).toBe("0:60");
    expect(countdown(59_000)).toBe("0:59");
    expect(countdown(9_000)).toBe("0:09");
    expect(countdown(-5_000)).toBe("0:00");
    expect(countdown(90_000)).toBe("1:30");
  });

  it("an answer is new when written after the one seen at the minimize", () => {
    const status = { alive: true, last_output_at: "2027-01-15T08:00:10.000Z" };
    expect(hasNewAnswer(status, "2027-01-15T08:00:05.000Z")).toBe(true);
    expect(hasNewAnswer(status, "2027-01-15T08:00:10.000Z")).toBe(false);
    expect(hasNewAnswer(status, ""), "nothing written when minimized").toBe(true);
    expect(hasNewAnswer(status, null), "never minimized here").toBe(false);
    expect(hasNewAnswer({ ...status, alive: false }, "")).toBe(false);
    expect(hasNewAnswer({ alive: true, last_output_at: null }, "")).toBe(false);
  });

  it("ties what was seen to one opening of one agent", () => {
    const agent = { choice: { mode: "custom" as const, harness: "claude" }, label: "Custom", harness: "claude", model: null, effort: null, opened_at: "T1" };
    expect(answerSeenKey({ session: "pdo-support-operator", alive: true, agent })).toBe("pdo-support-operator@T1");
    expect(answerSeenKey({ session: "pdo-support-operator", alive: false, agent: null })).toBeNull();
  });
});

describe("with Runners provided", () => {
  it("offers every harness: a Runner may carry one this machine lacks", () => {
    const offered = offeredCatalog(catalog, true);
    const last = { mode: "profile", profile_id: "gpt" } as const;
    expect(installedCatalog(offered).builtin.map((h) => h.name)).toEqual(["claude", "copilot"]);
    expect(initialChoice(last, profiles, offered)).toEqual(last);
    expect(offeredCatalog(catalog, false)).toBe(catalog);
  });
});

describe("refusalBanner", () => {
  const refusal = { code: "no_runner", harness: "claude", reason: "No Runner is connected", remedy: "Connect one." };
  it("names the harness no Runner carries, else says there is no Runner", () => {
    expect(refusalBanner(refusal)).toEqual({
      title: "The support agent has no Runner to run on",
      text: "No Runner is connected. Connect one.",
    });
    expect(refusalBanner({ ...refusal, code: "harness_not_carried" }).title).toBe("No Runner carries claude");
    expect(refusalBanner({ ...refusal, code: "harness_not_installed" }).title).toBe("claude is not installed on this machine");
    expect(refusalBanner({ code: "unknown_profile", harness: null, reason: "no agentic profile `x`", remedy: null })).toEqual({
      title: "This agent cannot open",
      text: "no agentic profile `x`",
    });
  });
});

describe("asideLine", () => {
  it("says after how long it was set aside, and where it resumes", () => {
    const aside = { idle_secs: 1800, resuming: false, refusal: null };
    expect(asideLine(aside, "aws-1")).toBe("Set aside after 30 min without a question. It keeps its conversation.");
    expect(asideLine({ ...aside, idle_secs: null }, "aws-1")).toBe("Set aside. It keeps its conversation.");
    expect(asideLine({ ...aside, resuming: true }, "aws-1")).toBe("Resuming on aws-1…");
    expect(asideLine({ ...aside, resuming: true }, null)).toBe("Resuming…");
  });
});

describe("pipelineDoctorQuestion", () => {
  it("invokes pipeline-doctor on the pipeline, the question left to type", () => {
    expect(pipelineDoctorQuestion("Feature with review")).toBe(
      "/pipeline-doctor source pipeline : Feature with review question : ",
    );
  });
});
