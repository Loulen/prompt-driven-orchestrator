import { describe, expect, it } from "vitest";
import { inheritedChain } from "../settings/model/agentProfiles";
import type { InstanceSettings } from "../settings/model/settings";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import { pipeline as entry, profile, project, SETTINGS } from "../test/launchDaemon";
import { table } from "../test/table";
import { attachmentBadge, formatAttachmentSize, mergeAttachments, overLimitIndices } from "./model/attachments";
import { inheritedAgentText } from "./model/inheritedAgent";
import * as launch from "./model/launchProject";
import * as form from "./model/newRunForm";
import { runAgentOf } from "./model/runAgent";
import * as rights from "./model/runCreationRights";
import { runLaunchGate, type RunLaunchGateInput } from "./model/runLaunchGate";
import { startAgainPrefill } from "./model/startAgain";

/** The rules of New Run that a scenario would only reach by its corners. */

const VARIABLES = {
  n: { var_type: "int", default: 3 },
  ratio: { var_type: "float", default: 0.5 },
  on: { var_type: "bool", default: false },
  tags: { var_type: "list", default: ["a"] },
  note: { var_type: "string", default: "" },
} as PipelineListEntry["variables"];

describe("the variables of a launch", () => {
  it("are the ones changed, each read in its type", () => {
    const pipeline = entry("p", { variables: VARIABLES });
    const read = (typed: Record<string, string>) => [form.buildVariables(typed, pipeline), form.overrideCount(typed, pipeline)];
    table<Record<string, string>, unknown[]>(
      {
        nothing: [{}, [{}, 0]],
        "one the Pipeline does not declare": [{ other: "1" }, [{}, 0]],
        "a default typed again": [{ n: "3", on: "false", note: "" }, [{}, 0]],
        numbers: [{ n: "-12", ratio: "1.25" }, [{ n: -12, ratio: 1.25 }, 2]],
        "an int cuts a decimal": [{ n: "4.9" }, [{ n: 4 }, 1]],
        "not a number is 0": [{ n: "abc", ratio: "abc" }, [{ n: 0, ratio: 0 }, 2]],
        "only the word true is true": [{ on: "true" }, [{ on: true }, 1]],
        "yes is false": [{ on: "yes" }, [{ on: false }, 1]],
        "a list in JSON": [{ tags: '["x", 2]' }, [{ tags: ["x", 2] }, 1]],
        "a list between commas": [{ tags: " x, y ,z" }, [{ tags: ["x", "y", "z"] }, 1]],
        "text as it is": [{ note: " 12 " }, [{ note: " 12 " }, 1]],
      },
      read,
    );
    expect(form.overrideCount({ n: "9" }, undefined)).toBe(0);
  });
});

describe("the sandbox of a launch (ADR-0031)", () => {
  const settings = (over: object, docker = true) =>
    ({ ...SETTINGS, sandbox_docker: { available: docker, reason: docker ? null : "no socket", checked_at: "" }, ...over }) as unknown as InstanceSettings;
  const by = (effective: string | null, reason: string | null = null) => ({ default_sandbox: { effective, reason, source: "stored", stored: effective, env: null, default: "off" } });
  type Case = { settings: InstanceSettings | null; sandbox: string; mode: "run" | "trigger" };
  it("is what was chosen, else the instance's; an unknown profile or an absent Docker is never replaced in silence", () => {
    const state = (over: Partial<form.SandboxState>): form.SandboxState => ({
      dockerUnavailable: false, sandboxReason: undefined, sandboxProfiles: SETTINGS.sandbox_profiles, missingProfile: false, instanceDefaultSandbox: "off", effectiveSandbox: "off", sandboxDoomed: false, inheritedDefaultReason: null, ...over,
    });
    const noDocker = { dockerUnavailable: true, sandboxReason: "no socket" };
    table<Case, form.SandboxState>(
      {
        "settings not read": [{ settings: null, sandbox: "", mode: "run" }, state({ sandboxProfiles: [], instanceDefaultSandbox: null, effectiveSandbox: null })],
        "settings not read, a profile chosen": [{ settings: null, sandbox: "gone", mode: "run" }, state({ sandboxProfiles: [], instanceDefaultSandbox: null, effectiveSandbox: "gone" })],
        "no default is off": [{ settings: settings(by(null)), sandbox: "", mode: "run" }, state({})],
        "the default inherited": [{ settings: settings(by("full")), sandbox: "", mode: "run" }, state({ instanceDefaultSandbox: "full", effectiveSandbox: "full" })],
        "one chosen over it": [{ settings: settings(by("full")), sandbox: "off", mode: "run" }, state({ instanceDefaultSandbox: "full" })],
        "a profile that is gone": [{ settings: settings({}), sandbox: "gone", mode: "trigger" }, state({ missingProfile: true, effectiveSandbox: "gone" })],
        "no Docker, a profile": [{ settings: settings({}, false), sandbox: "full", mode: "run" }, state({ ...noDocker, effectiveSandbox: "full", sandboxDoomed: true })],
        "no Docker, a profile inherited": [{ settings: settings(by("full"), false), sandbox: "", mode: "run" }, state({ ...noDocker, instanceDefaultSandbox: "full", effectiveSandbox: "full", sandboxDoomed: true })],
        "no Docker, off": [{ settings: settings(by("full"), false), sandbox: "off", mode: "run" }, state({ ...noDocker, instanceDefaultSandbox: "full" })],
        "no Docker now, a Trigger fires later": [{ settings: settings({}, false), sandbox: "full", mode: "trigger" }, state({ ...noDocker, effectiveSandbox: "full" })],
        "a default that names no profile": [{ settings: settings(by("gone", "no such profile")), sandbox: "", mode: "run" }, state({ instanceDefaultSandbox: "gone", effectiveSandbox: "gone", inheritedDefaultReason: "no such profile" })],
        "the same, off chosen": [{ settings: settings(by("gone", "no such profile")), sandbox: "off", mode: "run" }, state({ instanceDefaultSandbox: "gone" })],
      },
      form.sandboxState,
    );
  });

  it("its harness: the one chosen, else the instance's, else claude, unknown until the settings are read", () => {
    const harness = (effective: string | null) => ({ ...SETTINGS, default_harness: { effective } }) as unknown as InstanceSettings;
    const read = (input: { settings: InstanceSettings | null; harness: string }) => {
      const { catalog, ...rest } = form.harnessState(input);
      return [rest.instanceDefaultHarness, rest.effectiveHarness, JSON.stringify(catalog).includes("claude")];
    };
    table<Parameters<typeof read>[0], unknown[]>(
      {
        "not read": [{ settings: null, harness: "" }, [null, null, true]],
        "not read, one chosen": [{ settings: null, harness: "codex" }, [null, "codex", true]],
        "none set": [{ settings: harness(null), harness: "" }, ["claude", "claude", true]],
        "one set": [{ settings: harness("pi"), harness: "" }, ["pi", "pi", true]],
        "one chosen over it": [{ settings: harness("pi"), harness: "codex" }, ["pi", "codex", true]],
      },
      read,
    );
  });
});

describe("whether Run may be pressed", () => {
  const READY: RunLaunchGateInput = {
    noRepo: false, projectId: "p1", launchProject: { name: "Shop" }, targetRepo: "/r", repoValid: true, repoError: null, primaryInProject: true, selectedPipeline: entry("p"),
    hasRequiredPrompt: true, missingProfile: false, sandboxDoomed: false, secondariesReady: true, provisioningValid: true, envValid: true, attachmentsOverLimit: false,
  };
  const gate = (over: Partial<RunLaunchGateInput>) => {
    const { canLaunch, launchBlockReason, outsideProjectReason, noRepoReason } = runLaunchGate({ ...READY, ...over });
    return [canLaunch, launchBlockReason ?? "", outsideProjectReason ?? "", noRepoReason ?? ""];
  };
  it("everything it needs, and why not when the form can name it", () => {
    const outside = "/r is not a repository of Shop.";
    const choose = "A Run without repository stays in a Project: choose one.";
    table<Partial<RunLaunchGateInput>, unknown[]>(
      {
        ready: [{}, [true, "", "", ""]],
        "a repository not judged yet": [{ repoValid: null }, [false, "", "", ""]],
        "no Pipeline": [{ selectedPipeline: undefined }, [false, "", "", ""]],
        "no prompt": [{ hasRequiredPrompt: false }, [false, "", "", ""]],
        "a profile that is gone": [{ missingProfile: true }, [false, "", "", ""]],
        "no Docker for its sandbox": [{ sandboxDoomed: true }, [false, "", "", ""]],
        "a secondary not judged": [{ secondariesReady: false }, [false, "", "", ""]],
        "a bad variable": [{ envValid: false }, [false, "", "", ""]],
        "too many files": [{ attachmentsOverLimit: true }, [false, "", "", ""]],
        "a provisioning conflict": [{ provisioningValid: false, provisioningBlockReason: "conflict" }, [false, "conflict", "", ""]],
        "outside its Project": [{ primaryInProject: false, targetRepo: " /r " }, [false, outside, outside, ""]],
        "outside its Project, in conflict too": [{ primaryInProject: false, provisioningValid: false, provisioningBlockReason: "conflict" }, [false, outside, outside, ""]],
        "an empty field is outside nothing": [{ primaryInProject: false, targetRepo: " ", repoValid: null }, [false, "", "", ""]],
        "a refused path says its own reason": [{ primaryInProject: false, repoValid: false, repoError: "no such folder" }, [false, "no such folder", outside, ""]],
        "a refused path without a reason": [{ primaryInProject: false, repoValid: false }, [false, outside, outside, ""]],
        "in several Projects": [{ launchProject: null, ambiguousReason: "pick one" }, [false, "pick one", "", ""]],
        "without repository": [{ noRepo: true, repoValid: null, secondariesReady: false, primaryInProject: false, provisioningValid: false, provisioningBlockReason: "conflict", targetRepo: "" }, [true, "", "", ""]],
        "without repository nor Project": [{ noRepo: true, projectId: null, launchProject: null }, [false, choose, "", choose]],
        "without repository nor prompt": [{ noRepo: true, hasRequiredPrompt: false }, [false, "", "", ""]],
      },
      gate,
    );
  });
});

describe("whether a Trigger may be created or saved (#160, #161)", () => {
  const READY = { repoValid: true as boolean | null, selectedPipeline: entry("p") as PipelineListEntry | undefined, triggerName: "Nightly", resolvedCron: "0 9 * * *", missingProfile: false, guardCommand: "", input: "Sweep" };
  it("its name, its schedule, its repository, its Pipeline, and a prompt from the guard or the template when it needs one", () => {
    const reason = "This pipeline requires a prompt. Add a guard command, an input template, or mark the pipeline prompt-not-required.";
    const silent = entry("p", { prompt_required: undefined });
    table<Partial<typeof READY>, [boolean, string | null]>(
      {
        ready: [{}, [true, null]],
        "a blank name": [{ triggerName: "  " }, [false, null]],
        "no schedule": [{ resolvedCron: "" }, [false, null]],
        "a repository not judged yet": [{ repoValid: null }, [false, null]],
        "no Pipeline": [{ selectedPipeline: undefined, input: "" }, [false, null]],
        "a profile that is gone": [{ missingProfile: true }, [false, null]],
        "no prompt": [{ input: " ", guardCommand: " " }, [false, reason]],
        "the guard writes it": [{ input: "", guardCommand: "gh issue list" }, [true, null]],
        "a Pipeline that needs none": [{ input: "", selectedPipeline: entry("p", { prompt_required: false }) }, [true, null]],
        "one that does not say needs one": [{ input: "", selectedPipeline: silent }, [false, reason]],
      },
      (over) => {
        const given = { ...READY, ...over };
        const triggerInputRejectReason = form.triggerInputRejectReason({ ...given, mode: "trigger", promptOptional: form.promptOptional(given.selectedPipeline) });
        return [form.canCreateTrigger({ ...given, triggerInputRejectReason }), triggerInputRejectReason];
      },
    );
    expect(form.triggerInputRejectReason({ mode: "run", selectedPipeline: entry("p"), promptOptional: false, guardCommand: "", input: "" })).toBeNull();
  });

  it("a verdict is for the path it was given for: a repository judged says nothing of the next one", () => {
    table<[boolean | null, string | null, string], boolean | null>(
      { "the same path": [[true, "/r/a", " /r/a "], true], "another path": [[true, "/r/a", "/r/b"], null], refused: [[false, "/r/a", "/r/b"], false], "not judged": [[null, null, "/r/a"], null] },
      (given) => form.freshRepoVerdict(...given),
    );
  });
});

describe("the Projects of a launch (ADR-0087)", () => {
  const shop = project("p1", "shop", ["/r/a", "/r/b/"]);
  const Blog = project("p2", "Blog", ["/r/c", "/r/a"], { primary_repo: "/r/a" });
  const alpha = project("p3", "alpha", []);
  const all = [shop, Blog, alpha];
  const some = (over: Partial<rights.RunCreationRights>): rights.RunCreationRights => ({ ...rights.UNKNOWN_RIGHTS, known: true, allowedProjects: all, ...over });
  const names = (projects: { name: string }[]) => projects.map((p) => p.name);

  it("the ones offered, and the one the form opens on", () => {
    expect(names(launch.offeredProjects(rights.UNKNOWN_RIGHTS, all))).toEqual(["alpha", "Blog", "shop"]);
    expect(names(launch.offeredProjects(some({ allowedProjects: [shop] }), all))).toEqual(["alpha", "Blog", "shop"]);
    expect(names(launch.offeredProjects(some({ allowedProjects: [shop, Blog], hiddenProjects: [alpha] }), all))).toEqual(["Blog", "shop"]);
    const offered = launch.offeredProjects(rights.UNKNOWN_RIGHTS, all);
    const inside = some({ outsideProjects: false });
    table<[string | null, rights.RunCreationRights?, boolean?, typeof all?], string | null>(
      {
        "never chosen: the first": [[null], "p3"],
        "the last one": [["p1"], "p1"],
        "the last one is gone": [["p9"], "p3"],
        "none, last time": [[launch.NO_PROJECT], null],
        "none, not allowed any more": [[launch.NO_PROJECT, inside], "p3"],
        "none, the disk not readable": [[launch.NO_PROJECT, some({ canBrowse: false })], "p3"],
        "only searched: none rather than the first": [[null, inside, true], null],
        "only searched, the last one": [["p2", inside, true], "p2"],
        "nothing offered": [[null, inside, false, []], null],
      },
      ([last, r = rights.UNKNOWN_RIGHTS, searchOnly, list = offered]) => launch.initialProject(list, r, last, searchOnly),
    );
  });

  it("the repositories of each", () => {
    expect([launch.projectSecondaries(null, "/r/a"), launch.projectSecondaries(Blog, " /r/c ")]).toEqual([[], ["/r/a"]]);
    expect([launch.projectDefaultSecondaries(null), launch.projectDefaultSecondaries(shop), launch.projectDefaultSecondaries({ ...shop, included: [{ path: "/r/b", read_only: true }] })]).toEqual([[], [], [{ path: "/r/b", readOnly: true }]]);
    table<string, [boolean, string[]]>(
      {
        "one of its repositories": ["/r/c", [true, ["Blog"]]],
        "written with its slashes": [" /r/c// ", [true, ["Blog"]]],
        "written with a dot": ["/r/c/.", [true, ["Blog"]]],
        "of two of them": ["/r/a", [true, ["shop", "Blog"]]],
        "of another": ["/r/b/", [false, ["shop"]]],
        "of none": ["/r/z", [false, []]],
        empty: [" ", [false, []]],
      },
      (path) => [launch.launchesInProject(Blog, path), names(launch.projectsHolding(all, path))],
    );
    expect(launch.launchesInProject(null, "/r/z")).toBe(true);
    expect([["b"], ["b", "A"], ["c", "B", "a", "b"]].map(launch.ambiguousRepository)).toEqual([
      "This repository is in b: pick its Project.",
      "This repository is in A and b: pick its Project.",
      "This repository is in a, B, b and c: pick its Project.",
    ]);
    expect(all.map((p) => [launch.repoCount(p), launch.memberNames(p)])).toEqual([["2 repos", "a · b"], ["2 repos", "a · c"], ["0 repos", ""]]);
    expect(launch.repoCount({ ...shop, members: ["/r/a"] })).toBe("1 repo");
    const groups = { shop: { label: "shop", repos: ["/r/a", "/r/b/"], projectId: "p1" }, Blog: { label: "Blog", repos: ["/r/c", "/r/a"], projectId: "p2" } };
    expect([launch.projectRepoGroups(all, null), launch.projectRepoGroups(all, Blog), launch.projectRepoGroups(all, alpha)]).toEqual([[groups.shop, groups.Blog], [groups.Blog], []]);
    const alone = { ...shop, id: "alone", name: "alone", members: ["/r/alone"] };
    expect(launch.projectRepoGroups([alone], null).map((g) => g.repos)).toEqual([["/r/alone"]]);
  });

  it("the last one is remembered, unless the browser keeps nothing", () => {
    localStorage.clear();
    expect(launch.readLastProject()).toBeNull();
    const kept = [];
    for (const id of ["p1", null]) {
      launch.writeLastProject(id);
      kept.push(launch.readLastProject());
    }
    expect(kept).toEqual(["p1", launch.NO_PROJECT]);
    const storage = Object.getOwnPropertyDescriptor(window, "localStorage")!;
    Object.defineProperty(window, "localStorage", { configurable: true, get: () => { throw new Error("refused"); } });
    try {
      launch.writeLastProject("p2");
      expect(launch.readLastProject()).toBeNull();
    } finally {
      Object.defineProperty(window, "localStorage", storage);
    }
  });

  const YES = { decision: "allow" } as const;
  const no = (sentence: string) => ({ decision: "deny", reason: "policy", sentence }) as const;
  type Answers = Parameters<typeof rights.runCreationRights>[1];
  it("where a Run may be created: the disk, no Project, then each Project, as asked", () => {
    expect(rights.runCreationQuestions([shop, Blog])).toEqual([
      { resource: "repository", verb: "read" },
      { resource: "run", verb: "create", projects: [] },
      { resource: "run", verb: "create", projects: ["p1"] },
      { resource: "run", verb: "create", projects: ["p2"] },
    ]);
    const read = (answers: Answers) => {
      const r = rights.runCreationRights([shop, Blog], answers);
      return [names(r.allowedProjects).join(" "), r.canBrowse, r.outsideProjects, rights.isRestricted(r), rights.searchesOnly(r), rights.canCreateOutsideProjects(r), rights.whyNoRunAnywhere(r) ?? "", rights.hiddenProjectsNote(r) ?? ""];
    };
    table<Answers, unknown[]>(
      {
        "everything allowed": [[YES, YES, YES, YES], ["shop Blog", true, true, false, false, true, "", ""]],
        "one Project": [[YES, YES, no("not Blog"), YES], ["Blog", true, true, true, false, true, "", "1 Project(s) hidden: you can't create Runs there."]],
        "Projects only": [[YES, no("not outside"), YES, YES], ["shop Blog", true, false, true, false, false, "", ""]],
        "not the disk": [[no("no disk"), YES, YES, no("x")], ["shop", false, true, true, true, false, "", "1 Project(s) hidden: you can't create Runs there."]],
        "nowhere, the disk is what is missing": [[no("no disk"), YES, no("a"), no("b")], ["", false, true, true, true, false, "no disk", "2 Project(s) hidden: you can't create Runs there."]],
        "nowhere at all": [[no("no disk"), no("not outside"), no("a"), no("b")], ["", false, false, true, true, false, "not outside", "2 Project(s) hidden: you can't create Runs there."]],
      },
      read,
    );
    expect([rights.isRestricted(rights.UNKNOWN_RIGHTS), rights.searchesOnly(rights.UNKNOWN_RIGHTS), rights.canCreateSomeRun(rights.UNKNOWN_RIGHTS)]).toEqual([false, false, true]);
    expect(rights.whyNoRunAnywhere(some({ canBrowse: false, outsideProjects: false, allowedProjects: [] }))).toBeTruthy();
  });

  it("the repository the form opens on: the most recent one offered, one that names its Project when it only searches", () => {
    const only = (over: Partial<rights.RunCreationRights>) => some({ allowedProjects: [shop, Blog], ...over });
    table<[rights.RunCreationRights, string[], (string | null)?], string | null>(
      {
        "nothing refused": [[rights.UNKNOWN_RIGHTS, ["/z", "/r/c"]], "/z"],
        "nothing recent": [[rights.UNKNOWN_RIGHTS, []], null],
        "a hidden Project's is skipped": [[only({ allowedProjects: [shop], hiddenProjects: [Blog] }), ["/r/c", "/r/b/"]], "/r/b/"],
        "outside every Project": [[only({ hiddenProjects: [alpha] }), ["/z", "/r/c"]], "/z"],
        "outside, not allowed": [[only({ outsideProjects: false }), ["/z", "/r/c"]], "/r/c"],
        "no recent one is offered: the first": [[only({ outsideProjects: false }), ["/z"]], "/r/c"],
        "it only searches: no first": [[only({ canBrowse: false }), ["/z"]], null],
        "it only searches: not one of two Projects": [[only({ canBrowse: false }), ["/r/a", "/r/c"]], "/r/c"],
        "unless the last Project holds it": [[only({ canBrowse: false }), ["/r/a", "/r/c"], "p1"], "/r/a"],
      },
      ([r, recent, last]) => rights.prefillRepo(r, recent, all, last),
    );
    expect(rights.repoGroups(only({ hiddenProjects: [alpha] }), ["/r/a", "/z"], all).map((g) => [g.label, g.repos, g.projectId ?? "none"])).toEqual([
      ["Blog", ["/r/c", "/r/a"], "p2"],
      ["shop", ["/r/a", "/r/b/"], "p1"],
      ["Other", ["/z"], "none"],
    ]);
    expect(rights.repoGroups(only({ outsideProjects: false, allowedProjects: [alpha, shop] }), ["/z"], all).map((g) => g.label)).toEqual(["shop"]);
    // A Projet of a single repository offers it.
    expect(rights.repoGroups(only({ outsideProjects: false, allowedProjects: [{ ...shop, members: ["/r/alone"] }] }), [], all).map((g) => g.repos)).toEqual([["/r/alone"]]);
  });
});

describe("the agent a Run gets (CORE-381)", () => {
  const profiles = [profile("cheap", "Cheap", "claude", "haiku"), profile("pro", "Pro", "codex", "o5")];
  const instance = { defaultHarness: "pi" };
  type Tier = Parameters<typeof inheritedChain>;
  const chain = (own: Tier[2], mine: string | null) => inheritedChain(profiles, instance, own, mine);
  const byProfile = (id: string) => ({ choice: { mode: "profile" as const, profile_id: id } });

  it("what « Inherit » says, tier by tier", () => {
    const said = ([own, mine, name = null]: [Tier[2], string | null, (string | null)?]) => {
      const { title, summary = "", help = "", warn } = inheritedAgentText(chain(own, mine), name);
      return [summary, help, warn, ...title.split("\n").filter((line) => !line.startsWith("Instance <"))];
    };
    const override = "Choose a profile to override it for this Run only.";
    expect({
      nothing: said([null, null]),
      mine: said([null, "cheap"]),
      "mine, in a Project": said([null, "cheap", "Shop"]),
      "the Project's, over mine": said([byProfile("pro"), "cheap", "Shop"]),
      "the Project's alone": said([byProfile("pro"), null]),
      "mine, deleted": said([null, "gone"]),
    }).toEqual({
      nothing: ["", "", false, "Inherits pi · — · — · pi · — · —", "Project: none", "You: none", "Instance: pi · — · —"],
      mine: ["Cheap (your default)", `Inherits Cheap from your default; the Run is in no Project. ${override}`, false, "Inherits Cheap · claude · haiku · —", "Project: none", "You: Cheap", "Instance: —"],
      "mine, in a Project": ["Cheap (your default)", `Inherits Cheap from your default; the Project sets none. ${override}`, false, "Inherits Cheap · claude · haiku · —", "Project: none", "You: Cheap", "Instance: —"],
      "the Project's, over mine": ["Pro (project)", `Inherits Pro from the Project Shop, before your default. ${override}`, false, "Inherits Pro · codex · o5 · —", "Project: Pro", "You: Cheap (the Project wins)", "Instance: —"],
      "the Project's alone": ["Pro (project)", `Inherits Pro from the Project, before your default. ${override}`, false, "Inherits Pro · codex · o5 · —", "Project: Pro", "You: none", "Instance: —"],
      "mine, deleted": ["", `Your default profile was deleted: the instance applies (pi · — · —). ${override}`, true, "Inherits pi · — · — · pi · — · —", "Project: none", "You: deleted profile", "Instance: pi · — · —"],
    });
  });

  it("the harness the sections are told", () => {
    const custom = (harness: string) => ({ mode: "custom" as const, harness });
    table<[Parameters<typeof runAgentOf>[0], string, boolean], string | null>(
      {
        inherited: [[undefined, "", true], "pi"],
        "inherited, not read yet": [[{ mode: "inherit" }, "", false], null],
        "an edited Trigger's": [[{ mode: "inherit" }, " codex ", false], "codex"],
        "a profile's, over a Trigger's": [[{ mode: "profile", profile_id: "cheap" }, "codex", true], "claude"],
        "a profile that is gone": [[{ mode: "profile", profile_id: "gone" }, "codex", true], null],
        custom: [[custom(" opencode "), "codex", true], "opencode"],
        "custom left blank": [[custom(" "), "", true], "pi"],
      },
      ([choice, legacy, read]) => runAgentOf(choice, legacy, profiles, chain(null, null), read),
    );
  });
});

describe("the attachments of a Run (#779)", () => {
  const file = (name: string, size: number) => new File([new Uint8Array(size)], name);
  it("one of the same name takes its place; what overflows stays out, the rest goes in", () => {
    const { next, replaced, refused } = mergeAttachments([file("a", 4), file("b", 3), file("c", 1)], [file("b", 5), file("d", 1), file("a", 3), file("e", 1)], 10);
    expect([next.map((f) => `${f.name}${f.size}`), replaced, refused.map((f) => f.name)]).toEqual([["a3", "b5", "c1", "e1"], ["b", "a"], ["d"]]);
    expect(mergeAttachments([], [file("a", 10)], 10).next).toHaveLength(1);
    expect([...overLimitIndices([file("a", 4), file("b", 4), file("c", 4), file("d", 1)], 8)]).toEqual([2, 3]);
  });
  it("its size and its badge", () => {
    expect([1023, 1024, 1536, 1024 ** 2 - 1, 1024 ** 2, 2.55 * 1024 ** 2].map(formatAttachmentSize)).toEqual(["1023 B", "1 KB", "2 KB", "1024 KB", "1.0 MB", "2.5 MB"]);
    expect(["a.md", "archive.tar.gz", "photo.jpeg2000", ".env", "Makefile", "odd."].map(attachmentBadge)).toEqual(["MD", "GZ", "JPEG", "FILE", "FILE", "FILE"]);
  });
});

it("« Start again » gives back what the Run had, and nothing it had not", () => {
  const pin = (repo: string) => ({ repo }) as never;
  table<Parameters<typeof startAgainPrefill>[0], object>(
    {
      all: [{ project_id: "p1", target_repo: "/r/a", target_repos: [pin("/r/b"), pin(" ")], input: "Fix" } as never, { project: "p1", repositories: ["/r/a", "/r/b"], input: "Fix" }],
      "no repository": [{ project_id: null, target_repo: null, target_repos: [pin("/r/b")], input: "" } as never, {}],
      "a repository alone": [{ target_repo: "/r/a" } as never, { repositories: ["/r/a"] }],
    },
    startAgainPrefill,
  );
});

it("a Trigger is made, then saved, without the spaces typed around its fields; a blank cap is none", () => {
  const typed = (over: object = {}) => ({
    selectedPipeline: entry("p"), triggerName: " Nightly ", resolvedCron: "0 9 * * *", input: " Sweep ", guardCommand: " test -s inbox ", targetRepo: " /r ", projectId: null, sourceBranch: "main",
    allowOverlap: true, maxConcurrent: " 2 ", sandbox: "", harness: "", agentChoice: { mode: "inherit" as const }, skills: [], autoName: true, variables: {}, targetRepos: undefined, ...over,
  });
  const { name, input_template, guard_command, target_repo, max_concurrent } = form.buildTriggerUpdatePayload(typed());
  expect([form.buildTriggerCreatePayload(typed()), { name, input_template, guard_command, target_repo, max_concurrent }]).toEqual([
    {
      "name": "Nightly",
      "pipeline_id": "p",
      "cron": "0 9 * * *",
      "input_template": "Sweep",
      "guard_command": "test -s inbox",
      "target_repo": "/r",
      "source_branch": "main",
      "overlap_policy": "allow",
      "max_concurrent": 2,
      "sandbox": null,
      "harness": null,
      "agent_choice": null,
      "auto_name": true,
      "variables": {},
    },
    { name: "Nightly", input_template: "Sweep", guard_command: "test -s inbox", target_repo: "/r", max_concurrent: 2 },
  ]);
  const caps = [{ maxConcurrent: "  " }, { allowOverlap: false }].map(typed);
  expect(caps.map((fields) => [form.buildTriggerCreatePayload(fields).max_concurrent, form.buildTriggerUpdatePayload(fields).max_concurrent])).toEqual([[undefined, null], [undefined, null]]);
});
