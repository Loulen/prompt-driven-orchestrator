import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { harnessCatalog } from "../harness/model/catalog";
import { announceHarnessCatalogueChanged } from "../harness/store/useHarnessCatalog";
import type { AgentChoice } from "../shared/generated/AgentChoice";
import AgentControl from "./components/AgentControl";
import { agentProfile, type SettingsDaemon } from "../test/settingsDaemon";
import { footer, go, marks, openSettings, row, section, startSettings, stopSettings, toasts } from "../test/settingsScreen";
import { at, click, look, pick, press, settle, shown, tap, type, why } from "../test/steps";
import { forbid, held, refuse } from "../test/workspaceDaemon";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../test/modalFrame";
import { announceAgentProfilesChanged } from "./store/useAgentProfiles";

forgetModalFrames();

/**
 * Settings › Agents: the named combinations of harness, model and effort, who still names
 * one before it goes, and the profile an instance or a person runs on.
 */

const UNION = {
  name: "union", source: "descriptor", installed: true, version: "union 1.0", probed_at: "2025-12-30T10:00:00Z", has_effort: true,
  models: ["union-alpha", "GPT5.4", "union-beta"], model_contexts: { "union-alpha": "200k" }, efforts: ["off", "low", "high"], model_efforts: { "union-alpha": ["off"], "GPT5.4": ["off", "low", "xhigh"] },
};
const GONE = { name: "copilot", source: "builtin", installed: false, models: [], efforts: [], has_effort: true, version: null };

let daemon: SettingsDaemon;
beforeEach(() => {
  daemon = startSettings();
  (daemon.state.harnesses.harnesses as unknown[]).push(GONE, structuredClone(UNION));
  daemon.state.agentProfiles = [
    { ...agentProfile("default", "claude"), name: "Default" },
    { ...agentProfile("deep", "union", "GPT5.4", "low"), name: "Deep work", updated_at: "2026-01-01T10:00:00Z" },
    { ...agentProfile("quick", "opencode", "glm-5"), name: "Quick", updated_at: "2025-12-31T10:00:00Z" },
  ];
});
afterEach(stopSettings);

const open = async () => {
  const app = await openSettings();
  await go("agents");
  return app;
};
const modal = () => look("agent-profile-modal");
const edit = (name: string) => click(document.querySelector(`[aria-label="Edit ${name}"]`)!);
const remove = (name: string) => click(document.querySelector(`[aria-label="Delete ${name}"]`)!);
/** The window that asks before a deletion. */
const confirm = () => screen.queryByRole("dialog", { name: /^Delete / });
const table = () => look("agent-profiles-panel");
const named = (name: string) => at("agent-profile-modal").querySelector<HTMLInputElement>("input")!.value === name;

describe("the agent profiles", () => {
  it("are laid out with their combination and their last edit, the built-in one kept from deletion", async () => {
    await open();
    // A table for a screen reader too: under each column, a cell.
    expect(screen.getAllByRole("row").map((row) => row.querySelectorAll("[role=columnheader], [role=cell]").length)).toEqual([6, 6, 6, 6]);
    expect(section("agent-profiles")).toEqual([
      "Agent profiles",
      "<zap: Saved at once>‹Saved at once› [<plus> New profile]",
      "Name Harness Model Effort Edited",
      "[Default <lock: Built in>]‹Default› claude‹claude› – – – [<pencil> Edit Default] [off <trash2> Delete Default]",
      "[Deep work]‹Deep work› union‹union› GPT5.4‹GPT5.4› low 1 d ago‹2026-01-01T10:00:00Z› [<pencil> Edit Deep work] [<trash2> Delete Deep work]",
      "[Quick]‹Quick› opencode‹opencode› glm-5‹glm-5› – 2 d ago‹2025-12-31T10:00:00Z› [<pencil> Edit Quick] [<trash2> Delete Quick]",
    ]);
    // The name opens the editor, the other cells nothing.
    await click(at("agent-profile-row-deep").querySelectorAll("[role=cell]")[1]);
    expect(modal()).toBeNull();
    await click(at("agent-profile-row-deep").querySelector(".set-prow__name")!);
    expect(modal()).toEqual([
      "Edit agent profile‹Edit agent profile›",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close]",
      "Name‹Name›",
      "{: Deep work}",
      "Harness‹Required›",
      "[union <chevron-down>]",
      "Model‹Optional›",
      "[GPT5.4 <chevron-down>] 3 models · probed 3 d ago [<refresh-cw> Refresh models]",
      "Effort‹Optional›",
      "[Default] [off] [on low] [xhigh]",
      "[Cancel] [Save profile]",
    ]);
  });

  it("are created with a free name and a harness; the model and the effort follow the harness", async () => {
    await open();
    await click("agent-profile-new");
    const create = () => [look("agent-profile-save"), look("agent-profile-cancel")].join(" ");
    const steps: unknown[] = [screen.getByRole("dialog", { name: "New agent profile" }) === at("agent-profile-modal"), modal(), create()];
    const choose = async (harness: string) => {
      await click("agent-profile-harness");
      steps.push(look("agent-profile-harness-menu"));
      await click(`agent-profile-harness-option-${harness}`);
      await settle(300);
    };
    await type(at("agent-profile-modal").querySelector("input")!, "Fresh");
    steps.push(["a name, no harness yet", create()]);
    await type(at("agent-profile-modal").querySelector("input")!, "  ");
    await choose("union");
    steps.push(["a blank name", create()]);
    for (const name of ["deep WORK ", "Fresh"]) {
      await type(at("agent-profile-modal").querySelector("input")!, name);
      steps.push([name, create()]);
    }
    await click("agent-profile-model-trigger");
    steps.push(document.querySelector("[data-testid=agent-profile-model-option-default]")!.parentElement!.textContent);
    await click("agent-profile-model-option-GPT5.4");
    await click("agent-profile-effort-option-xhigh");
    steps.push(modal());
    await pick("agent-profile-harness", "agent-profile-harness-option-claude");
    steps.push(modal());
    await pick("agent-profile-model-trigger", "agent-profile-model-option-custom");
    const field = at("agent-profile-model-input");
    await type(field, " opus-6 ");
    fireEvent.blur(field);
    await click("agent-profile-effort-option-high");
    expect(steps).toEqual([
      true,
      [
        "New agent profile‹New agent profile›",
        "[<minus> Zoom out] [100%] [<plus> Zoom in]",
        "[<maximize2> Expand] [<x> Close]",
        "Name‹Name›",
        "{: ()}",
        "Harness‹Required›",
        "[Choose a harness… <chevron-down>]",
        "[Cancel] [off Create]",
      ],
      "[off Create] [Cancel]",
      ["a name, no harness yet", "[off Create] [Cancel]"],
      [
        "[<check> Choose a harness…]",
        "Built-in‹Embedded harnesses›",
        "[claude]",
        "[opencode]",
        "[off copilot not installed]",
        "From descriptors‹~/.pdo/harnesses/descriptors.yaml›",
        "[union]",
      ],
      ["a blank name", "[off Create] [Cancel]"],
      ["deep WORK ", "[off Create] [Cancel]"],
      ["Fresh", "[Create] [Cancel]"],
      "Defaultunion-alpha200kGPT5.4union-betaCustom…",
      [
        "New agent profile‹New agent profile›",
        "[<minus> Zoom out] [100%] [<plus> Zoom in]",
        "[<maximize2> Expand] [<x> Close]",
        "Name‹Name›",
        "{: Fresh}",
        "Harness‹Required›",
        "[union <chevron-down>]",
        "Model‹Optional›",
        "[GPT5.4 <chevron-down>] 3 models · probed 3 d ago [<refresh-cw> Refresh models]",
        "Effort‹Optional›",
        "[Default] [off] [low] [on xhigh]",
        "[Cancel] [Create]",
      ],
      [
        "New agent profile‹New agent profile›",
        "[<minus> Zoom out] [100%] [<plus> Zoom in]",
        "[<maximize2> Expand] [<x> Close]",
        "Name‹Name›",
        "{: Fresh}",
        "Harness‹Required›",
        "[claude <chevron-down>]",
        "Model‹Optional›",
        "[default model <chevron-down>] 2 models · not probed [<refresh-cw> Refresh models]",
        "Effort‹Optional›",
        "[on Default] [low] [high]",
        "[Cancel] [Create]",
      ],
    ]);
    await click("agent-profile-save");
    expect([daemon.sent(), modal(), table()?.at(-1), footer()]).toEqual([
      ["POST /settings/agent-profiles {\"name\":\"Fresh\",\"harness\":\"claude\",\"model\":\"opus-6\",\"effort\":\"high\"}"],
      null,
      "[Fresh]‹Fresh› claude‹claude› opus-6‹opus-6› high – [<pencil> Edit Fresh] [<trash2> Delete Fresh]",
      null,
    ]);
  });

  it("are edited in the same window, which stays open and says why when the daemon refuses", async () => {
    await open();
    await edit("Deep work");
    expect(named("Deep work")).toBe(true);
    expect(at("agent-profile-modal")).toHaveAccessibleName("Edit Deep work");
    const name = () => at("agent-profile-modal").querySelector("input")!;
    // A letter is for the field: the window stays, and only Escape is its own.
    expect([await press("D", {}, name()), shown("agent-profile-modal")]).toEqual([true, true]);
    // Its own name in another case is still its own.
    await type(name(), "DEEP work");
    await click("agent-profile-effort-option-default");
    daemon.on("PUT /settings/agent-profiles/deep", refuse("this name is reserved"));
    await click("agent-profile-save");
    expect([daemon.sent(), look("agent-profile-modal")?.filter((l) => /reserved/.test(l)), table()?.[2]]).toEqual([
      ["PUT /settings/agent-profiles/deep {\"name\":\"DEEP work\",\"harness\":\"union\",\"model\":\"GPT5.4\",\"effort\":null}"],
      ["this name is reserved‹this name is reserved›"],
      "[Deep work]‹Deep work› union‹union› GPT5.4‹GPT5.4› low 1 d ago‹2026-01-01T10:00:00Z› [<pencil> Edit Deep work] [<trash2> Delete Deep work]",
    ]);
    daemon.on("PUT /settings/agent-profiles/deep", () => {
      daemon.state.agentProfiles[1] = { ...daemon.state.agentProfiles[1], name: "DEEP work", effort: null } as never;
      return daemon.state.agentProfiles[1];
    });
    await click("agent-profile-save");
    expect([daemon.sent(), modal(), table()?.[2]]).toEqual([
      ["PUT /settings/agent-profiles/deep {\"name\":\"DEEP work\",\"harness\":\"union\",\"model\":\"GPT5.4\",\"effort\":null}"],
      null,
      "[DEEP work]‹DEEP work› union‹union› GPT5.4‹GPT5.4› – 1 d ago‹2026-01-01T10:00:00Z› [<pencil> Edit DEEP work] [<trash2> Delete DEEP work]",
    ]);
  });

  it("leave the window by Escape, Cancel, the ✕ or outside, one layer at a time and without a word sent", async () => {
    const app = await open();
    const ways: [string, () => Promise<unknown>][] = [
      ["Escape", () => press("Escape")],
      ["Cancel", () => click("agent-profile-cancel")],
      ["the ✕", () => click(at("agent-profile-modal").querySelector("[aria-label^=Close]")!)],
      ["outside", () => tap("agent-profile-backdrop")],
    ];
    // The page underneath hears nothing of the key that closed the window.
    const heard: string[] = [];
    const below = (event: KeyboardEvent) => heard.push(event.key);
    document.addEventListener("keydown", below);
    // Only its name and its two buttons do something in a row.
    await click(at("agent-profile-row-quick").querySelectorAll("[role=cell]")[1]);
    expect(shown("agent-profile-modal")).toBe(false);
    for (const [way, leave] of ways) {
      await edit("Quick");
      // What the last one left typed is gone.
      expect([way, named("Quick")]).toEqual([way, true]);
      await type(at("agent-profile-modal").querySelector("input")!, "Quicker");
      await click("agent-profile-body");
      expect([way, shown("agent-profile-modal")]).toEqual([way, true]);
      await leave();
      expect([way, shown("agent-profile-modal"), shown("settings-surface")]).toEqual([way, false, true]);
    }
    document.removeEventListener("keydown", below);
    expect(heard).toEqual([]);
    await edit("Quick");
    expectModalFrame(at("agent-profile-modal"), "l");
    expectRememberedAs(at("agent-profile-modal"), "agent-profile");
    await click("agent-profile-harness");
    await settle(50);
    const layers = () => [shown("agent-profile-harness-menu"), shown("agent-profile-modal")];
    const before = layers();
    await press("Escape");
    await settle(500);
    expect([before, layers(), daemon.sent(), app.asked()]).toEqual([[true, true], [false, true], [], []]);
    // The key goes back to Settings once the window has gone.
    await press("Escape");
    expect([layers(), app.asked()]).toEqual([[false, false], []]);
    await press("Escape");
    expect(app.asked()).toEqual(["closed"]);
  });

  it("warn of an effort the chosen model does not take, and keep it until the person changes it", async () => {
    await open();
    await edit("Deep work");
    const efforts = () => [...at("agent-profile-modal").querySelectorAll("[role=radio]")].flatMap((radio) => look(radio)).concat(look("agent-profile-effort-unsupported") ?? []);
    const steps: unknown[] = [["GPT5.4", efforts()]];
    for (const model of ["union-alpha", "union-beta"]) {
      await pick("agent-profile-model-trigger", `agent-profile-model-option-${model}`);
      steps.push([model, efforts()]);
    }
    await pick("agent-profile-model-trigger", "agent-profile-model-option-union-alpha");
    await click("agent-profile-effort-option-default");
    steps.push(["reset", efforts()]);
    await click("agent-profile-cancel");
    // A harness without an effort axis, then one the catalogue does not know.
    await edit("Quick");
    steps.push(["opencode", efforts(), look("agent-profile-models-probed"), look("agent-profile-models-refresh")]);
    await click("agent-profile-cancel");
    daemon.state.agentProfiles[2] = { ...agentProfile("quick", "homemade", "m1", "turbo"), name: "Quick" };
    act(announceAgentProfilesChanged);
    await settle();
    await edit("Quick");
    steps.push(["homemade", modal()]);
    expect(steps).toEqual([
      ["GPT5.4", ["[Default]", "[off]", "[on low]", "[xhigh]"]],
      [
        "union-alpha",
        [
          "[Default]",
          "[off]",
          "[off on low]",
          "<triangle-alert> Unsupported‹\"low\" is not supported by the selected model. Pick a supported level, or Default to unset.›",
        ],
      ],
      ["union-beta", ["[Default]", "[off]", "[on low]", "[high]"]],
      ["reset", ["[on Default]", "[off]"]],
      ["opencode", ["[off on Default]"], ["no model listed · not probed"], ["[<refresh-cw> Refresh models]"]],
      [
        "homemade",
        [
          "Edit agent profile‹Edit agent profile›",
          "[<minus> Zoom out] [100%] [<plus> Zoom in]",
          "[<maximize2> Expand] [<x> Close]",
          "Name‹Name›",
          "{: Quick}",
          "Harness‹Required›",
          "[homemade <chevron-down>]",
          "Model‹Optional›",
          "{type a model id…: m1} [off <refresh-cw> Refresh models]",
          "Effort‹Optional›",
          "[Default] [on turbo]",
          "[Cancel] [Save profile]",
        ],
      ],
    ]);
  });

  it("probe the models of a harness again, for every catalogue on the page", async () => {
    await open();
    await edit("Deep work");
    const line = () => [look("agent-profile-models-probed"), look("agent-profile-models-failed"), look("agent-profile-models-refresh"), at("agent-profile-models-refresh").className.includes("animate-spin")];
    const steps: unknown[] = [line()];
    const probe = held(null);
    daemon.on("POST /settings/harnesses/union/refresh", probe.answer);
    await click("agent-profile-models-refresh");
    steps.push(line());
    Object.assign(daemon.state.harnesses.harnesses![3], { models: ["union-gamma"], probed_at: "2026-01-02T09:59:50Z" });
    probe.release();
    await settle();
    steps.push(line());
    // Another browser refreshed it.
    Object.assign(daemon.state.harnesses.harnesses![3], { models: ["union-gamma", "union-delta"] });
    act(announceHarnessCatalogueChanged);
    await settle();
    steps.push(line());
    daemon.on("POST /settings/harnesses/union/refresh", refuse("union: no answer after 30 s", 502));
    await click("agent-profile-models-refresh");
    steps.push(line());
    expect(steps).toEqual([
      [["3 models · probed 3 d ago"], null, ["[<refresh-cw> Refresh models]"], false],
      [["Probing…"], null, ["[off <refresh-cw> Refresh models]"], true],
      [["1 model · probed just now"], null, ["[<refresh-cw> Refresh models]"], false],
      [["2 models · probed just now"], null, ["[<refresh-cw> Refresh models]"], false],
      [null, ["union: no answer after 30 s‹union: no answer after 30 s›"], ["[<refresh-cw> Refresh models]"], false],
    ]);
    expect(daemon.sent()).toEqual(["POST /settings/harnesses/union/refresh", "POST /settings/harnesses/union/refresh"]);
  });

  it("are deleted once the person has read who names them", async () => {
    await open();
    const referents = { profile_id: "quick", instance: false, pipelines: [], runs: [], projects: [], triggers: [], actor_defaults: 0 };
    const said: unknown[] = [];
    for (const more of [
      {},
      { actor_defaults: 1 },
      { instance: true, projects: [{ name: "shop" }], triggers: [{ name: "nightly" }], pipelines: [{ name: "implement" }], runs: [{ run_id: "r1", name: "fix it" }, { run_id: "r2", name: null }], actor_defaults: 3 },
    ]) {
      daemon.on("GET /settings/agent-profiles/quick/referents", { ...referents, ...more });
      await remove("Quick");
      said.push(look(confirm()!));
      await press("Escape");
    }
    expect(said).toEqual([
      ["Delete Quick?‹Delete Quick?›", "[100%] [<maximize2> Expand] [<x> Close]", "No live reference", "[Cancel] [Delete]"],
      [
        "Delete Quick?‹Delete Quick?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "1 reference moves to the next tier",
        "1 person's default‹1 person's default›",
        "[Cancel] [Delete]",
      ],
      [
        "Delete Quick?‹Delete Quick?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "7 references move to the next tier",
        "instance, project shop, trigger nightly, pipeline implement, run fix it, run r2, 3 people's default‹instance, project shop, trigger nightly, pipeline implement, run fix it, run r2, 3 people's default›",
        "[Cancel] [Delete]",
      ],
    ]);
    expect([daemon.sent(), confirm()]).toEqual([[], null]);
    daemon.on("GET /settings/agent-profiles/quick/referents", refuse("the store is busy", 500));
    await remove("Quick");
    const failures = [at("agent-profiles-panel").parentElement!.querySelector("[role=alert]")?.textContent];
    daemon.on("GET /settings/agent-profiles/quick/referents", referents);
    daemon.on("DELETE /settings/agent-profiles/quick", refuse("still in use"));
    await remove("Quick");
    await click(confirm()!.querySelector(".d-btn--danger")!);
    failures.push(at("agent-profiles-panel").parentElement!.querySelector("[role=alert]")?.textContent);
    expect([failures, confirm()]).toEqual([["the store is busy", "still in use"], null]);
    await remove("Deep work");
    await click(confirm()!.querySelector(".d-btn--danger")!);
    expect([daemon.sent(), table(), at("agent-profiles-panel").parentElement!.querySelector("[role=alert]")]).toEqual([
      ["DELETE /settings/agent-profiles/quick", "DELETE /settings/agent-profiles/deep"],
      [
        "Name Harness Model Effort Edited",
        "[Default <lock: Built in>]‹Default› claude‹claude› – – – [<pencil> Edit Default] [off <trash2> Delete Default]",
        "[Quick]‹Quick› opencode‹opencode› glm-5‹glm-5› – 2 d ago‹2025-12-31T10:00:00Z› [<pencil> Edit Quick] [<trash2> Delete Quick]",
      ],
      null,
    ]);
  });

  it("are read only for a person who may not change them, each control saying why", async () => {
    Object.assign(daemon.state.denied, {
      "agent_profile create": "You may not create agent profiles.",
      "agent_profile update quick": "You may not change Quick.",
      "agent_profile delete quick": "You may not delete Quick.",
      "agent_profile delete default": "You may not delete Default.",
      "instance_settings refresh_catalogue": "You may not refresh the models.",
    });
    await open();
    await settle(100);
    const reasons = [await why("agent-profile-new")];
    for (const label of ["Edit Quick", "Delete Quick", "Delete Default", "Edit Deep work"]) reasons.push(await why(document.querySelector(`[aria-label="${label}"]`)!));
    await click("agent-profile-new");
    await edit("Quick");
    expect([reasons, modal()]).toEqual([
      [
        "New profileYou may not create agent profiles.",
        "Edit QuickYou may not change Quick.",
        "Delete QuickYou may not delete Quick.",
        "Delete DefaultYou may not delete Default.",
        null,
      ],
      null,
    ]);
    await click(at("agent-profile-row-quick").querySelector(".set-prow__name")!);
    await settle(100);
    expect([modal(), at("agent-profile-modal").getAttribute("aria-label"), at("agent-profile-modal").querySelector("fieldset")!.disabled, await why("agent-profile-save"), await why("agent-profile-models-refresh")]).toEqual([
      [
        "Agent profile‹Agent profile›",
        "[<minus> Zoom out] [100%] [<plus> Zoom in]",
        "[<maximize2> Expand] [<x> Close]",
        "Name‹Name›",
        "{: Quick}",
        "Harness‹Required›",
        "[opencode <chevron-down>]",
        "Model‹Optional›",
        "{type a model id…: glm-5} no model listed · not probed [off <refresh-cw> Refresh models]",
        "Effort‹Optional›",
        "[off on Default]",
        "You may not change Quick.‹You may not change Quick.›",
        "[Cancel] [off Save profile]",
      ],
      "Quick",
      true,
      "You may not change Quick.",
      "Refresh modelsYou may not refresh the models.",
    ]);
    await click("agent-profile-save");
    await click("agent-profile-cancel");
    await edit("Deep work");
    await settle(100);
    expect([at("agent-profile-modal").querySelector("fieldset")!.disabled, look("agent-profile-save"), shown("agent-profile-read-only")]).toEqual([false, ["[Save profile]"], false]);
    expect(daemon.sent()).toEqual([]);
  });

  it("give the daemon's sentence instead of the table when they may not be read", async () => {
    daemon.on("GET /settings/agent-profiles", forbid("You may not read the agent profiles."));
    await open();
    expect(section("agent-profiles")).toEqual(["Agent profiles", "<zap: Saved at once>‹Saved at once›", "<bot> You may not read the agent profiles."]);
  });
});

describe("the agent an instance runs on", () => {
  /** The control alone, over the choices a pipeline, a Run or a Project gives it. */
  async function control(choice: AgentChoice | null, over: object = {}) {
    const asked: unknown[] = [];
    function Held() {
      const [value, setValue] = useState(choice);
      return (
        <AgentControl
          choice={value}
          onChange={(next) => {
            asked.push(next);
            setValue(next);
          }}
          profiles={daemon.state.agentProfiles}
          catalog={harnessCatalog(daemon.state.harnesses)}
          inherited={{ harness: "claude", model: null, effort: "high" }}
          {...over}
        />
      );
    }
    const view = render(<Held />);
    await settle();
    return { asked, unmount: view.unmount };
  }
  const trigger = () => [at("agent-control").dataset.choice, at("agent-control").getAttribute("aria-expanded"), at("agent-control").getAttribute("aria-invalid"), look("agent-control-root")];

  it("says what each choice resolves to, a missing profile included", async () => {
    const said: unknown[] = [];
    for (const [choice, over] of [
      [null, {}],
      [{ mode: "inherit" }, { inheritedSummary: "from the Project", inheritedTitle: "Inherits Quick\nProject: Quick", showLabel: false }],
      [{ mode: "profile", profile_id: "deep" }, {}],
      [{ mode: "profile", profile_id: "gone" }, {}],
      [{ mode: "custom", harness: "opencode", model: "glm-5", effort: null }, { label: "Reviewer" }],
      [{ mode: "custom", harness: "homemade", model: "m1", effort: "turbo" }, {}],
    ] as [AgentChoice | null, object][]) {
      const { unmount } = await control(choice, over);
      const shut = trigger();
      fireEvent.pointerEnter(at("agent-control"));
      fireEvent.mouseMove(at("agent-control"));
      fireEvent.focus(at("agent-control"));
      await settle(1000);
      said.push([shut, look("tooltip-content"), at("agent-control").getAttribute("aria-label")]);
      unmount();
    }
    expect(said).toEqual([
      [["inherit", "false", null, ["Agent [<icon> Inherit claude · — · high <chevron-down>]"]], ["Inherit · claude · — · high"], null],
      [["inherit", "false", null, ["[<icon> Inherit from the Project <chevron-down>]"]], ["Inherits Quick Project: Quick"], "Agent"],
      [["profile:deep", "false", null, ["Agent [U Deep work union · GPT5.4 · low <chevron-down>]"]], ["Deep work · union · GPT5.4 · low"], null],
      [
        ["profile:gone", "false", "true", ["Agent [bad <triangle-alert> gone missing · claude · — · high <chevron-down>]"]],
        ["gone: missing, resolution continues at the next tier"],
        null,
      ],
      [["custom", "false", null, ["Reviewer [<icon> Custom opencode · glm-5 · — <chevron-down>]"]], ["Custom · opencode · glm-5 · —"], null],
      [["custom", "false", null, ["Agent [H Custom homemade · m1 · turbo <chevron-down>]"]], ["Custom · homemade · m1 · turbo"], null],
    ]);
    // One this browser listed before it was deleted keeps its name.
    const settings = await openSettings();
    await go("agents");
    settings.unmount();
    const known = await control({ mode: "profile", profile_id: "deep" }, { profiles: [] });
    expect(trigger()[3]).toEqual(["Agent [bad <triangle-alert> Deep work missing · claude · — · high <chevron-down>]"]);
    known.unmount();
    // The efforts of a harness the catalogue does not know stay open to a choice.
    await control({ mode: "custom", harness: "homemade", model: "m1", effort: "turbo" });
    await click("agent-control");
    await click("agent-control-choice-custom");
    expect(look("agent-control-popover")).toEqual([
      "[<chevron-left> Custom combination]",
      "Harness [homemade <chevron-down>]",
      "Model {type a model id…: m1}",
      "Effort",
      "[Default] [on turbo]",
      "[Apply]",
    ]);
  });

  it("is a named profile, the inherited one or a combination of one's own", async () => {
    const { asked } = await control(null);
    const list = () => look("agent-control-popover");
    await click("agent-control");
    const steps: unknown[] = [list()];
    await click("agent-control-choice-deep");
    steps.push(trigger());
    await click("agent-control");
    steps.push([...at("agent-control-popover").querySelectorAll("[aria-pressed=true]")].map((r) => r.textContent));
    await click("agent-control-choice-custom");
    steps.push(list());
    // Back to the list, nothing chosen.
    await click(at("agent-control-popover").querySelector(".ln-agent__back")!);
    await click("agent-control-choice-custom");
    await click(at("agent-control-popover").querySelector("[data-slot=dropdown-menu-trigger]")!);
    await click([...document.querySelectorAll("[role=menuitem]")].find((item) => item.textContent === "union")!);
    await settle(300);
    await pick("agent-control-custom-model-trigger", "agent-control-custom-model-option-union-alpha");
    await click("agent-control-custom-effort-option-off");
    steps.push(list());
    await click([...at("agent-control-popover").querySelectorAll("button")].find((b) => b.textContent === "Apply")!);
    steps.push(trigger());
    await click("agent-control");
    await click("agent-control-choice-custom");
    steps.push(list());
    await click(at("agent-control-popover").querySelector(".ln-agent__back")!);
    await click("agent-control-choice-inherit");
    steps.push(trigger());
    expect(steps).toEqual([
      [
        "[on <check> <icon> Inherit claude · — · high]‹Inherit · claude · — · high (— = the harness default)›",
        "Profiles",
        "[<icon> Default claude · — · —]‹Default · claude · — · — (— = the harness default)› [U Deep work union · GPT5.4 · low]‹Deep work · union · GPT5.4 · low (— = the harness default)› [<icon> Quick opencode · glm-5 · —]‹Quick · opencode · glm-5 · — (— = the harness default)›",
        "[<sliders-horizontal> Custom…]‹Custom…›",
      ],
      ["profile:deep", "false", null, ["Agent [U Deep work union · GPT5.4 · low <chevron-down>]"]],
      ["UDeep workunion · GPT5.4 · low"],
      [
        "[<chevron-left> Custom combination]",
        "Harness [claude <chevron-down>]",
        "Model [default model <chevron-down>]",
        "Effort",
        "[Default] [low] [on high]",
        "[Apply]",
      ],
      [
        "[<chevron-left> Custom combination]",
        "Harness [union <chevron-down>]",
        "Model [union-alpha <chevron-down>]",
        "Effort",
        "[Default] [on off]",
        "[Apply]",
      ],
      ["custom", "false", null, ["Agent [U Custom union · union-alpha · off <chevron-down>]"]],
      [
        "[<chevron-left> Custom combination]",
        "Harness [union <chevron-down>]",
        "Model [union-alpha <chevron-down>]",
        "Effort",
        "[Default] [on off]",
        "[Apply]",
      ],
      ["inherit", "false", null, ["Agent [<icon> Inherit claude · — · high <chevron-down>]"]],
    ]);
    expect(asked).toEqual([{ mode: "profile", profile_id: "deep" }, { mode: "custom", harness: "union", model: "union-alpha", effort: "off" }, { mode: "inherit" }]);
  });

  it("keeps an effort the model picked next does not take, and says so until the person changes it", async () => {
    const { asked } = await control({ mode: "custom", harness: "union", model: "GPT5.4", effort: "low" });
    await click("agent-control");
    await click("agent-control-choice-custom");
    // The names a screen reader gets: a group « Effort », and each of its efforts its own.
    const pane = () => look("agent-control-popover", { roles: true });
    const steps: unknown[] = [pane(), within(screen.getByRole("radiogroup", { name: "Effort" })).getAllByRole("radio").map((radio) => radio.getAttribute("aria-label") ?? radio.textContent)];
    expect(screen.getByRole("radiogroup", { name: "Effort" }).closest("label")).toBeNull();
    await pick("agent-control-custom-model-trigger", "agent-control-custom-model-option-union-alpha");
    steps.push(pane(), look("agent-control-custom-effort-option-passthrough"), at("agent-control-custom-effort-option-passthrough").dataset.unsupported);
    await click("agent-control-custom-effort-option-default");
    steps.push(pane());
    await click([...at("agent-control-popover").querySelectorAll("button")].find((b) => b.textContent === "Apply")!);
    expect([steps, asked]).toEqual([
      [
        [
          "(Agent) [<chevron-left> Custom combination]",
          "Harness [union <chevron-down>]",
          "Model [GPT5.4 <chevron-down>]",
          "Effort",
          "(Effort) [Default] [off] [on low] [xhigh]",
          "[Apply]",
        ],
        ["Default", "off", "low", "xhigh"],
        [
          "(Agent) [<chevron-left> Custom combination]",
          "Harness [union <chevron-down>]",
          "Model [union-alpha <chevron-down>]",
          "Effort",
          "(Effort) [Default] [off] [off on low]",
          `status! <triangle-alert> Unsupported‹"low" is not supported by the selected model. Pick a supported level, or Default to unset.›`,
          "[Apply]",
        ],
        ["[off on low]"],
        "true",
        [
          "(Agent) [<chevron-left> Custom combination]",
          "Harness [union <chevron-down>]",
          "Model [union-alpha <chevron-down>]",
          "Effort",
          "(Effort) [on Default] [off]",
          "[Apply]",
        ],
      ],
      [{ mode: "custom", harness: "union", model: "union-alpha", effort: null }],
    ]);
  });

  it("closes on Escape, outside or on itself, and not on a gesture inside", async () => {
    await control(null, { allowInherit: false });
    const ways: [string, () => unknown][] = [
      ["inside", () => fireEvent.pointerDown(at("agent-control-popover"))],
      ["outside", () => fireEvent.pointerDown(document.body)],
      ["Escape", () => press("Escape", {}, document.body)],
      ["itself", () => click("agent-control")],
    ];
    const left: unknown[] = [];
    for (const [way, gesture] of ways) {
      if (!shown("agent-control-popover")) await click("agent-control");
      await gesture();
      await settle();
      left.push([way, shown("agent-control-popover"), at("agent-control").getAttribute("aria-expanded")]);
    }
    expect(left).toEqual([["inside", true, "true"], ["outside", false, "false"], ["Escape", false, "false"], ["itself", false, "false"]]);
    await click("agent-control");
    expect(shown("agent-control-choice-inherit")).toBe(false);
  });

  it("is saved with the form of Settings", async () => {
    await open();
    const control = at("settings-page-agents").querySelector<HTMLElement>(".ln-agent__field")!;
    await click(control);
    await click(`${control.dataset.testid}-choice-deep`);
    expect([look(control), marks(), daemon.sent()]).toEqual([["[U Deep work union · GPT5.4 · low <chevron-down>]"], ["category agents", "section harness-models"], []]);
    await click("settings-save");
    expect(daemon.sent()).toEqual(["PUT /settings {\"agent_choice\":{\"mode\":\"profile\",\"profile_id\":\"deep\"}}"]);
  });
});

describe("my default", () => {
  const mine = () => section("my-default");
  const options = () => [...document.getElementById(at("my-default").querySelector("button")!.getAttribute("aria-controls")!)!.querySelectorAll("[role=option]")];
  const choose = async (name: string) => {
    await click(at("my-default").querySelector("button")!);
    await click(options().find((o) => o.textContent!.startsWith(name))!);
  };

  it("is written at once for the person alone, and None gives it up", async () => {
    const wait = held({ profile_id: null });
    daemon.on("GET /actors/me/agent-default", wait.answer);
    await open();
    const steps: unknown[] = [row("my-default")];
    expect(at("my-default").querySelector("button")).toHaveAccessibleName("My default agent profile");
    daemon.on("GET /actors/me/agent-default", () => ({ profile_id: daemon.state.agentDefault }));
    wait.release();
    await settle();
    steps.push(mine(), at("my-default-precedence").textContent);
    await click(at("my-default").querySelector("button")!);
    steps.push(options().map((o) => o.textContent));
    await press("Escape");
    await choose("Deep work");
    steps.push(row("my-default"), look("my-default"));
    await choose("None");
    steps.push(row("my-default"));
    expect(steps).toEqual([
      "[off Loading… <chevron-down>]",
      [
        "My default",
        "<user-round> Yours‹Your own choice, kept for you on the daemon and saved at once›",
        "Agent profile‹The named profile your executions run on when nothing finer chooses one›",
        "[None · inherit the instance <chevron-down>]‹None: the instance applies (claude · — · —)›",
        "Applies to‹Your Runs when neither the Run nor its Project names a profile; the Runs of the Triggers you edited last; your hosted sessions. A change applies to nodes started after it.›",
        "Your Runs when neither the Run nor its Project names a profile; the Runs of the Triggers you edited last; your hosted sessions. A change applies to nodes started after it.",
        "Precedence‹A finer tier chooses before a coarser one; your default never overrides what a Project, a Run or a node sets›",
        "Instance < You < Project < Run < Node",
      ],
      "Instance<You<Project<Run<Node",
      ["None · inherit the instanceclaude · — · —", "Defaultclaude · — · —", "Deep workunion · GPT5.4 · low", "Quickopencode · glm-5 · —"],
      "[Deep work union · GPT5.4 · low <chevron-down>]",
      ["[Deep work union · GPT5.4 · low <chevron-down>]‹Deep work · union · GPT5.4 · low›"],
      "[None · inherit the instance <chevron-down>]",
    ]);
    expect([daemon.sent(), footer()]).toEqual([["PUT /actors/me/agent-default {\"profile_id\":\"deep\"}", "PUT /actors/me/agent-default {\"profile_id\":null}"], null]);
  });

  it("says that the chosen profile is gone, and stays as it was when the choice is refused", async () => {
    daemon.state.agentDefault = "gone";
    // Not before the profiles are read.
    const profiles = held(structuredClone(daemon.state.agentProfiles));
    daemon.on("GET /settings/agent-profiles", () => profiles.answer().then((list) => ({ profiles: list })));
    await open();
    expect(document.body.textContent).not.toContain("deleted");
    profiles.release();
    await settle();
    expect(at("my-default").className).toContain("set-mydef--deleted");
    expect(look("my-default")).toEqual([
      "[deleted <chevron-down>]‹The profile you chose was deleted: your Runs resolve at the next tier, the instance (claude · — · —). Choose another one.›",
    ]);
    daemon.on("PUT /actors/me/agent-default", refuse("no", 500));
    await choose("Quick");
    expect([row("my-default"), toasts()]).toEqual(["[deleted <chevron-down>]", ["error: Saving your default agent profile failed: no"]]);
  });
});
