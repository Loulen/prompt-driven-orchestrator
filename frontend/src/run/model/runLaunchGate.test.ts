import { describe, expect, it } from "vitest";
import { legacyScope } from "../../test/legacy";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { runLaunchGate, type RunLaunchGateInput } from "./runLaunchGate";

const PIPELINE: PipelineListEntry = {
  id: "solo",
  name: "Solo",
  scope: legacyScope("instance"),
  path: "/p/solo.yaml",
  node_count: 1,
  modified: null,
  variables: {},
  prompt_required: false,
  validation: { kind: "all" },
};

const ok: RunLaunchGateInput = {
  noRepo: false,
  projectId: "p1",
  launchProject: { name: "Shop" },
  targetRepo: "/code/shop",
  repoValid: true,
  repoError: null,
  primaryInProject: true,
  selectedPipeline: PIPELINE,
  hasRequiredPrompt: true,
  missingProfile: false,
  sandboxDoomed: false,
  sandboxRefusal: null,
  secondariesReady: true,
  provisioningValid: true,
  envValid: true,
  attachmentsOverLimit: false,
};

describe("runLaunchGate", () => {
  it("lets a settled Run launch, and names a repository outside the Projet", () => {
    expect(runLaunchGate(ok)).toMatchObject({ canLaunch: true, launchBlockReason: undefined });
    const outside = runLaunchGate({ ...ok, primaryInProject: false, targetRepo: " /code/other " });
    expect(outside.canLaunch).toBe(false);
    expect(outside.launchBlockReason).toBe("/code/other is not a repository of Shop.");
  });

  it("blocks a Run its Sandbox would have refused, and says why", () => {
    const gate = runLaunchGate({ ...ok, sandboxRefusal: "No Runner here gives one" });
    expect(gate).toMatchObject({ canLaunch: false, launchBlockReason: "No Runner here gives one" });
  });

  it("gives the provisioning's reason when it alone blocks", () => {
    const gate = runLaunchGate({ ...ok, provisioningValid: false, provisioningBlockReason: "bad rule" });
    expect(gate).toMatchObject({ canLaunch: false, launchBlockReason: "bad rule" });
  });

  // CORE-383: without repository, neither the repository nor its provisioning counts; a Projet does.
  it("launches a Run without repository in a Projet, whatever the repository field holds", () => {
    const gate = runLaunchGate({
      ...ok,
      noRepo: true,
      repoValid: false,
      repoError: "Not a git repository",
      primaryInProject: false,
      provisioningValid: false,
      provisioningBlockReason: "bad rule",
    });
    expect(gate).toMatchObject({ canLaunch: true, launchBlockReason: undefined, noRepoReason: undefined });
  });

  it("refuses a Run without repository and without Projet, with why", () => {
    const gate = runLaunchGate({ ...ok, noRepo: true, projectId: null, launchProject: null });
    expect(gate.canLaunch).toBe(false);
    expect(gate.launchBlockReason).toBe("A Run without repository stays in a Project: choose one.");
    expect(gate.noRepoReason).toBe(gate.launchBlockReason);
  });
});
