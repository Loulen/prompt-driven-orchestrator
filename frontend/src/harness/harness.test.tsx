/**
 * What an agent runs on, as a person sets it: its harness, its model, its effort, each offered from
 * what the daemon read in the installed programs, and none of them ever lost.
 */
import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { type Asked, fakeDaemon, type FakeDaemon, later, refused, Status } from "../test/daemon";
import { at, click, look, press, settle, shown, type } from "../test/steps";
import { table } from "../test/table";
import EffortPicker from "./components/EffortPicker";
import HarnessLogo from "./components/HarnessLogo";
import HarnessSelect from "./components/HarnessSelect";
import ModelPicker from "./components/ModelPicker";
import { customDefaults, effortOffer, findHarnessOption, harnessCatalog, modelCount, probedAgo } from "./model/catalog";
import { harnessColor } from "./model/color";
import type { HarnessListItem } from "./model/harness";
import { foldHarnessOntoNode, foldNodeIntoHarnesses } from "./model/nodeHarness";
import { announceHarnessCatalogueChanged, useHarnessCatalog, useRefreshModels, useRefreshModelsRefused } from "./store/useHarnessCatalog";
import { useHarnessColor } from "./store/useHarnessColor";

const LEVELS = ["low", "medium", "high", "xhigh", "max"];
/** `claude` offers models and levels, and says which levels one of them takes; `opencode` has no effort; `mine` is not installed. */
const SERVED: HarnessListItem[] = [
  { name: "claude", source: "builtin", installed: true, models: ["opus", "haiku", "bare"], model_contexts: { opus: "1M" }, efforts: LEVELS, model_efforts: { haiku: ["low", "high"], bare: [] } },
  { name: "opencode", source: "builtin", installed: true, has_effort: false, can_cost: false, version: "1.2.3", probed_at: "2026-10-19T09:00:00.000Z" },
  { name: "copilot", source: "builtin", installed: false },
  { name: "seven", source: "descriptor", installed: true, efforts: ["min", "low", "medium", "high", "max", "ultra", "turbo"] },
];
const view = (harnesses?: HarnessListItem[]) => ({ path: null, names: [], rejected: [], reason: null, harnesses });

let daemon: FakeDaemon;
let served: HarnessListItem[] | undefined;
beforeEach(() => {
  served = structuredClone(SERVED);
  daemon = fakeDaemon({
    "GET /settings": () => ({ harness_descriptors: view(served) }),
    "POST /authorize": { decisions: [{ decision: "allow" }] },
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  expect(daemon.unknown.join()).toBe("");
});

interface Agent {
  harness: string;
  model: string | null;
  effort: string | null;
}
/** What the form of an agent does with the three pickers. */
function Form({ subject, value, set, locked }: { subject: string; value: Agent; set: (next: Partial<Agent>) => void; locked: boolean }) {
  const catalog = useHarnessCatalog();
  const option = findHarnessOption(catalog, value.harness || "claude");
  const offer = effortOffer(option, value.model);
  return (
    <>
      <HarnessSelect value={value.harness} onChange={(harness) => set({ harness })} catalog={catalog} inheritLabel="project default" inheritHint="claude" disabled={locked} data-testid="harness" />
      <ModelPicker value={value.model} onChange={(model) => set({ model })} models={option?.models ?? []} contexts={option?.modelContexts} testid="model" subject={subject} />
      <EffortPicker value={value.effort} onChange={(effort) => set({ effort })} efforts={offer.levels} strict={offer.authoritative} disabled={locked || option?.hasEffort === false} testid="effort" />
    </>
  );
}
const NONE: Agent = { harness: "", model: null, effort: null };
let agent: Agent;
/** How many times a picker wrote. */
let writes: number;
/** Shows the form for another agent, as the page does when another node is selected. */
let select: (subject: string, next: Partial<Agent>) => Promise<void>;
async function open(from: Partial<Agent> = {}, locked = false) {
  agent = { ...NONE, ...from };
  let subject = "n1";
  writes = 0;
  const form = () => <Form subject={subject} value={agent} set={(next) => (writes++, (agent = { ...agent, ...next }), page.rerender(form()))} locked={locked} />;
  const page = render(form());
  select = async (to, next) => ((subject = to), (agent = { ...NONE, ...next }), page.rerender(form()), await settle());
  await settle();
}
const ALL = { roles: true };
const form = () => look(document.body, ALL);
const efforts = () => look(screen.getByRole("radiogroup", { name: "Effort" }).parentElement!, { ...ALL, sr: true });
const menu = () => look(screen.getByRole("menu"), { ...ALL, sr: true });
/** The rows of the open menu that stand out from the others. */
const lit = () => screen.getAllByRole("menuitem").filter((entry) => /(^| )bg-(selected|surface-2)( |$)/.test(entry.className)).map((entry) => entry.textContent);
const take = async (testId: string) => (await click(testId), await settle(300));

it("the harness is taken in a menu: the inherited one first, then the built-in ones and those of the descriptors", async () => {
  await open();
  expect(form()).toEqual(["[project default <chevron-down>] [default model <chevron-down>]", "(Effort) [on Default] [low] [medium] [high] [xhigh] [max]"]);
  await click("harness");
  expect(menu()).toEqual([
    "[<check> project default claude]",
    "Built-in: embedded harnesses‹Embedded harnesses›",
    "[claude]",
    "[opencode]",
    "[off copilot not installed]",
    "From descriptors: ~/.pdo/harnesses/descriptors.yaml‹~/.pdo/harnesses/descriptors.yaml›",
    "[seven]",
  ]);
  await take("harness-option-copilot");
  expect([agent.harness, shown("harness-menu")], "one that is not installed cannot be taken").toEqual(["", true]);
  await take("harness-option-seven");
  expect([agent, form()]).toEqual([{ harness: "seven", model: null, effort: null }, ["[seven <chevron-down>] {type a model id…: (type a model id…)}", "(Effort) [on Default] [min] [low] [medium] [high] [max] [ultra] [turbo]"]]);
  await click("harness");
  expect(menu()).toEqual([
    "[project default claude]",
    "Built-in: embedded harnesses‹Embedded harnesses›",
    "[claude]",
    "[opencode]",
    "[off copilot not installed]",
    "From descriptors: ~/.pdo/harnesses/descriptors.yaml‹~/.pdo/harnesses/descriptors.yaml›",
    "[<check> seven]",
  ]);
  expect(lit()).toEqual(["seven"]);
  expect(["copilot", "claude"].map((name) => at(`harness-option-${name}`).classList.contains("text-text-3")), "the one that is not installed is grey").toEqual([true, false]);
  await take("harness-option-inherit");
  expect([agent, look("harness")]).toEqual([{ harness: "", model: null, effort: null }, ["[project default <chevron-down>]"]]);
  // An empty section has no title.
  served = [SERVED[3]];
  await act(async () => announceHarnessCatalogueChanged());
  await click("harness");
  expect(menu()).toEqual(["[<check> project default claude]", "From descriptors: ~/.pdo/harnesses/descriptors.yaml‹~/.pdo/harnesses/descriptors.yaml›", "[seven]"]);
  await press("Escape");
  await settle(300);
  served = [SERVED[0]];
  await act(async () => announceHarnessCatalogueChanged());
  await click("harness");
  expect(menu()).toEqual(["[<check> project default claude]", "Built-in: embedded harnesses‹Embedded harnesses›", "[claude]"]);
});

it("the model is one of those the harness offers, or any other typed by hand", async () => {
  await open({ model: "opus" });
  await click("model-trigger");
  expect(menu()).toEqual(["[Default]", "[opus 1M]", "[haiku]", "[bare]", "---", "[Custom…]"]);
  expect(lit()).toEqual(["opus1M"]);
  await take("model-option-haiku");
  expect([agent.model, look("model-trigger")]).toEqual(["haiku", ["[haiku <chevron-down>]"]]);
  const custom = async (text: string, key: "Enter" | "Escape") => {
    await click("model-trigger");
    await take("model-option-custom");
    const field = at("model-input");
    expect(document.activeElement).toBe(field);
    const before = look(field)!.join();
    await type(field, text);
    await press(key, {}, field);
    return [before, agent.model, look("model-trigger")!.join()];
  };
  expect([await custom(" claude-opus-4-9[1m] ", "Enter"), await custom("never", "Escape"), await custom("  ", "Enter"), await custom("typed", "Enter")]).toEqual([
    ["{type a model id…: haiku}", "claude-opus-4-9[1m]", "[claude-opus-4-9[1m] <chevron-down>]"],
    ["{type a model id…: claude-opus-4-9[1m]}", "claude-opus-4-9[1m]", "[claude-opus-4-9[1m] <chevron-down>]"],
    ["{type a model id…: claude-opus-4-9[1m]}", null, "[default model <chevron-down>]"],
    ["{type a model id…: (type a model id…)}", "typed", "[typed <chevron-down>]"],
  ]);
  await click("model-trigger");
  expect(lit(), "a model of one's own is not in the list").toEqual([]);
  await take("model-option-default");
  expect([agent.model, look("model-trigger")]).toEqual([null, ["[default model <chevron-down>]"]]);
  await click("model-trigger");
  expect(lit()).toEqual(["Default"]);
});

it("without a list of models the field is there at once, and what is typed belongs to its agent", async () => {
  await open({ harness: "opencode", model: "acme/hand-made" });
  expect(form()).toEqual(["[opencode <chevron-down>] {type a model id…: acme/hand-made}", "(Effort) [off on Default]"]);
  expect(document.activeElement).toBe(document.body);
  const field = () => at("model-input") as HTMLInputElement;
  field().focus();
  field().blur();
  expect(writes, "a field crossed without typing writes nothing").toBe(0);
  field().focus();
  await type(field(), "acme/other");
  await press("r", {}, field());
  expect(field().value, "only Escape gives up what is typed").toBe("acme/other");
  expect(agent.model, "nothing is kept before the field is left").toBe("acme/hand-made");
  await press("Enter", {}, field());
  expect(agent.model).toBe("acme/other");
  await type(field(), "acme/draft");
  await press("Escape", {}, field());
  expect([field().value, agent.model]).toEqual(["acme/other", "acme/other"]);
  // Another agent is selected: neither the model nor the draft of the first one follows.
  await type(field(), "acme/draft");
  await select("n2", { harness: "opencode" });
  expect(field().value).toBe("");
  await type(field(), "acme/draft");
  await select("n3", { harness: "opencode" });
  field().focus();
  field().blur();
  expect([field().value, agent.model]).toEqual(["", null]);
  // The same agent, its model changed elsewhere.
  await select("n3", { harness: "opencode", model: "acme/elsewhere" });
  expect(field().value).toBe("acme/elsewhere");
  await select("n4", { harness: "claude" });
  await click("model-trigger");
  await take("model-option-custom");
  await type(field(), "half ty");
  await select("n5", { harness: "claude" });
  expect([shown("model-input"), agent.model]).toEqual([false, null]);
});

it("the effort is one of the levels served, Default for none, and one the model does not take is said", async () => {
  await open({ model: "opus" });
  const steps = [efforts()];
  await click("effort-option-high");
  steps.push([String(agent.effort)], efforts()!);
  await click("effort-option-default");
  steps.push([String(agent.effort)]);
  // A level written by hand stays, whatever it is.
  await select("n1", { model: "opus", effort: "turbo" });
  steps.push(efforts());
  await click("effort-option-passthrough");
  steps.push([String(agent.effort)]);
  const red = () => at("effort-option-passthrough").className.includes("text-st-blocked");
  expect(red(), "nobody knows whether it is taken").toBe(false);
  await select("n1", { model: "haiku", effort: "max" });
  expect(red()).toBe(true);
  steps.push(efforts());
  await click("effort-option-passthrough");
  steps.push([String(agent.effort)]);
  await click("effort-option-low");
  steps.push([String(agent.effort)], efforts()!);
  await select("n1", { model: "bare", effort: "low" });
  steps.push(efforts());
  await click("effort-option-default");
  steps.push([String(agent.effort)], efforts()!);
  await select("n1", { harness: "seven", effort: "" });
  steps.push(efforts());
  expect(steps).toEqual([
    ["(Effort) [on Default] [low] [medium] [high] [xhigh] [max]"],
    ["high"],
    ["(Effort) [Default] [low] [medium] [on high] [xhigh] [max]"],
    ["null"],
    ["(Effort) [Default] [low] [medium] [high] [xhigh] [max] [on turbo]"],
    ["turbo"],
    [
      "(Effort) [Default] [low] [high] [off on max]",
      "status! <triangle-alert> \"max\" is not supported by the selected model. Pick a supported level, or Default to unset. Unsupported‹\"max\" is not supported by the selected model. Pick a supported level, or Default to unset.›",
    ],
    ["max"],
    ["low"],
    ["(Effort) [Default] [on low] [high]"],
    [
      "(Effort) [Default] [off on low]",
      "status! <triangle-alert> \"low\" is not supported by the selected model. Pick a supported level, or Default to unset. Unsupported‹\"low\" is not supported by the selected model. Pick a supported level, or Default to unset.›",
    ],
    ["null"],
    ["(Effort) [on Default]"],
    ["(Effort) [on Default] [min] [low] [medium] [high] [max] [ultra] [turbo]"],
  ]);
  expect(document.querySelector("input[type=range]"), "a slider would rank levels that have no rank").toBeNull();
});

it("a harness without effort, or a form that is locked, shows the levels and takes none", async () => {
  await open({ harness: "opencode", effort: "high" });
  expect(efforts()).toEqual(["(Effort) [off Default] [off on high]"]);
  const group = () => screen.getByRole("radiogroup", { name: "Effort" }).getAttribute("aria-disabled");
  expect(group()).toBe("true");
  for (const radio of screen.getAllByRole("radio")) await click(radio);
  expect(agent.effort).toBe("high");
  cleanup();
  await open({ model: "opus" });
  expect(group()).toBeNull();
  cleanup();
  await open({ model: "opus" }, true);
  expect(form()).toEqual(["[off project default <chevron-down>] [opus <chevron-down>]", "(Effort) [off on Default] [off low] [off medium] [off high] [off xhigh] [off max]"]);
  await click("effort-option-low");
  await click("harness");
  expect([agent.effort, shown("harness-menu")]).toEqual([null, false]);
});

it("the pickers alone, told nothing more than a value and a list, are open and doubt nothing", async () => {
  const took = vi.fn();
  render(
    <>
      <ModelPicker value={null} onChange={took} models={["opus"]} testid="model" subject="n1" />
      <EffortPicker value="turbo" onChange={took} efforts={["low"]} testid="effort" />
    </>,
  );
  expect(form()).toEqual(["[default model <chevron-down>]", "(Effort) [Default] [low] [on turbo]"]);
  await click("model-trigger");
  expect(menu()).toEqual(["[Default]", "[opus]", "---", "[Custom…]"]);
  await take("model-option-opus");
  await click("effort-option-low");
  expect(took.mock.calls).toEqual([["opus"], ["low"]]);
});

/** The rows of Settings that read the models of a harness again. */
function Refresher() {
  const catalog = useHarnessCatalog();
  const { probing, failed, refresh } = useRefreshModels();
  const refusal = useRefreshModelsRefused();
  return (
    <ul>
      {catalog.builtin.map((h) => (
        <li key={h.name}>
          {h.name} {modelCount(h.models.length)} <button onClick={() => void refresh(h.name)}>{probing.has(h.name) ? "Reading…" : "Refresh"}</button> {failed[h.name]} {refusal}
        </li>
      ))}
    </ul>
  );
}
it("the models of a harness are read again when asked, one at a time, and every form learns them", async () => {
  daemon.on("GET /settings", new Status(500, {}));
  render(<Refresher />);
  await settle();
  // A daemon that does not answer: the two harnesses that always exist.
  expect(form()).toEqual(["claude no model listed [Refresh]", "opencode no model listed [Refresh]"]);
  daemon.on("GET /settings", () => ({ harness_descriptors: view(served) }));
  await act(async () => announceHarnessCatalogueChanged());
  await settle();
  const steps = [form()];
  const slow = later(null);
  const reads = ({ path }: Asked) => slow.answer().then(() => (/copilot|opencode/.test(path) ? new Status(500, { error: `${path.split("/")[3]}: not found` }) : ((served![0].models = ["opus"]), served![0])));
  daemon.on("POST /settings/harnesses/*/refresh", reads);
  const button = (i: number) => screen.getAllByRole("button")[i];
  await click(button(0));
  await click(button(0));
  await click(button(1));
  await click(button(2));
  steps.push(form());
  slow.release();
  await settle();
  steps.push(form());
  const again = later({});
  daemon.on("POST /settings/harnesses/*/refresh", again.answer);
  await click(button(2));
  steps.push(form());
  again.release();
  await settle();
  steps.push(form());
  expect(steps).toEqual([
    ["claude 3 models [Refresh]", "opencode no model listed [Refresh]", "copilot no model listed [Refresh]"],
    ["claude 3 models [Reading…]", "opencode no model listed [Reading…]", "copilot no model listed [Reading…]"],
    ["claude 1 model [Refresh]", "opencode no model listed [Refresh] opencode: not found", "copilot no model listed [Refresh] copilot: not found"],
    ["claude 1 model [Refresh]", "opencode no model listed [Refresh] opencode: not found", "copilot no model listed [Reading…]"],
    ["claude 1 model [Refresh]", "opencode no model listed [Refresh] opencode: not found", "copilot no model listed [Refresh]"],
  ]);
  expect(daemon.asked(/^POST .settings/)).toEqual(["POST /settings/harnesses/claude/refresh", "POST /settings/harnesses/opencode/refresh", "POST /settings/harnesses/copilot/refresh", "POST /settings/harnesses/copilot/refresh"]);
  cleanup();
  const reading = daemon.asked(/settings$/).length;
  await act(async () => announceHarnessCatalogueChanged());
  expect(daemon.asked(/settings$/).length, "a page that is gone reads nothing").toBe(reading);
  daemon.on("POST /authorize", { decisions: [{ decision: "deny", reason: "policy", sentence: "Ask an administrator." }] });
  render(<Refresher />);
  await settle();
  expect(form()![0]).toEqual("claude 1 model [Refresh] Ask an administrator.");
  expect(daemon.asked(/authorize/).at(-1)).toEqual("POST /authorize {\"operations\":[{\"resource\":\"instance_settings\",\"verb\":{\"action\":\"refresh_catalogue\"}}]}");
  daemon.on("POST /settings/harnesses/*/refresh", refused("Not you."));
  await click(button(1));
  expect(form()![1]).toEqual("opencode no model listed [Refresh] Not you. Ask an administrator.");
});

it("each first-party harness has its own mark, another one its initial on its own colour", () => {
  const logo = (name: string, props: object = {}) => {
    const { container, unmount } = render(<HarnessLogo harness={name} {...props} />);
    const el = container.firstElementChild as HTMLElement;
    const paths = [...el.querySelectorAll("path")];
    const drawn = [
      el.tagName.toLowerCase(),
      el.getAttribute("class"),
      el.getAttribute("role") ? `${el.getAttribute("role")} ${el.getAttribute("aria-label")}` : `hidden ${el.getAttribute("aria-hidden")}`,
      el.getAttribute("width") ? `${el.getAttribute("width")}x${el.getAttribute("height")} of ${el.getAttribute("viewBox")}` : el.getAttribute("style"),
      ...paths.map((p) => [p.style.fill, p.getAttribute("fill-opacity"), p.getAttribute("fill-rule"), p.getAttribute("clip-rule"), p.getAttribute("d")!.length > 20].filter((x) => x !== null).join(" ")),
      el.textContent,
    ].filter(Boolean);
    unmount();
    return drawn;
  };
  expect({ claude: logo("claude"), copilot: logo("copilot", { size: 20, label: "GitHub Copilot" }), opencode: logo("opencode"), pi: logo("pi", { className: "big" }) }).toEqual({
    claude: ["svg", "h-logo", "hidden true", "14x14 of 0 0 24 24", "var(--harness-mark-claude) true"],
    copilot: ["svg", "h-logo", "img GitHub Copilot", "20x20 of 0 0 24 24", "currentcolor true"],
    opencode: ["svg", "h-logo", "hidden true", "14x14 of 96 64 320 384", "currentcolor 0.45 true", "currentcolor evenodd evenodd true"],
    pi: ["svg", "h-logo big", "hidden true", "14x14 of 0 0 560 560", "currentcolor true", "currentcolor true", "currentcolor true"],
  });
  const ghost = [logo("ghost", { size: 16, label: "ghost" }), logo(" zed"), logo("")];
  expect(logo(" Claude ")).toEqual(logo("claude"));
  expect(ghost).toEqual([
    ["span", "h-logo h-logo--initial", "img ghost", "--h-logo-size: 16px; background: rgb(216, 79, 171);", "G"],
    ["span", "h-logo h-logo--initial", "hidden true", "--h-logo-size: 14px; background: rgb(216, 89, 79);", "Z"],
    ["span", "h-logo h-logo--initial", "hidden true", "--h-logo-size: 14px; background: rgb(214, 216, 79);", "?"],
  ]);
  // The graphs draw a harness in the same colour at each look, whatever its capitals.
  expect(["copilot", "claude", " Claude ", "future-harness", "Future-Harness", "another-harness"].map(harnessColor)).toEqual(["#58a6ff", "#f0883e", "#f0883e", "hsl(295 64% 58%)", "hsl(295 64% 58%)", "hsl(157 64% 58%)"]);
  const Dot = () => <i>{useHarnessColor()("claude")}</i>;
  expect(render(<Dot />).container.textContent).toBe("#f0883e");
  document.documentElement.dataset.mode = "light";
  const light = [harnessColor("future-harness"), harnessColor("")];
  delete document.documentElement.dataset.mode;
  expect(light).toEqual(["hsl(295 64% 34%)", "hsl(61 64% 34%)"]);
});

it("what the daemon says of its harnesses, and what it leaves out", () => {
  expect(harnessCatalog(view(SERVED))).toEqual({
    builtin: [
      {
        name: "claude",
        installed: true,
        models: ["opus", "haiku", "bare"],
        modelContexts: { opus: "1M" },
        efforts: ["low", "medium", "high", "xhigh", "max"],
        modelEfforts: { haiku: ["low", "high"], bare: [] },
        hasEffort: true,
        version: null,
        probedAt: null,
        canCost: true,
      },
      { name: "opencode", installed: true, models: [], modelContexts: {}, efforts: [], modelEfforts: {}, hasEffort: false, version: "1.2.3", probedAt: "2026-10-19T09:00:00.000Z", canCost: false },
      { name: "copilot", installed: false, models: [], modelContexts: {}, efforts: [], modelEfforts: {}, hasEffort: true, version: null, probedAt: null, canCost: true },
    ],
    descriptors: [
      {
        name: "seven",
        installed: true,
        models: [],
        modelContexts: {},
        efforts: ["min", "low", "medium", "high", "max", "ultra", "turbo"],
        modelEfforts: {},
        hasEffort: true,
        version: null,
        probedAt: null,
        canCost: true,
      },
    ],
  });
  expect([harnessCatalog(null), harnessCatalog(view())]).toEqual([
    {
      builtin: [
        { name: "claude", installed: true, models: [], modelContexts: {}, efforts: [], modelEfforts: {}, hasEffort: true, version: null },
        { name: "opencode", installed: true, models: [], modelContexts: {}, efforts: [], modelEfforts: {}, hasEffort: false, version: null, canCost: false },
      ],
      descriptors: [],
    },
    {
      builtin: [
        { name: "claude", installed: true, models: [], modelContexts: {}, efforts: [], modelEfforts: {}, hasEffort: true, version: null },
        { name: "opencode", installed: true, models: [], modelContexts: {}, efforts: [], modelEfforts: {}, hasEffort: false, version: null, canCost: false },
      ],
      descriptors: [],
    },
  ]);
  const catalog = harnessCatalog(view(SERVED));
  const pi = findHarnessOption(harnessCatalog(view([{ name: "pi", source: "builtin", installed: true, models: ["openrouter/stealth/union-alpha"], efforts: ["off", "low"], model_efforts: { "openrouter/stealth/union-alpha": ["off"] } }])), "pi");
  const opus = { harness: "claude", model: "opus", effort: null };
  table(
    {
      "the levels of this model": [[pi, "openrouter/stealth/union-alpha"], { levels: ["off"], authoritative: true }],
      "none for this model": [[findHarnessOption(catalog, "claude"), "bare"], { levels: [], authoritative: true }],
      "a model it says nothing of": [[pi, "openrouter/other"], { levels: ["off", "low"], authoritative: false }],
      "a model named like a property": [[pi, "constructor"], { levels: ["off", "low"], authoritative: false }],
      "no model": [[pi, null], { levels: ["off", "low"], authoritative: false }],
      "an empty model": [[pi, ""], { levels: ["off", "low"], authoritative: false }],
      "an older daemon": [[{ ...pi!, modelEfforts: undefined }, "openrouter/stealth/union-alpha"], { levels: ["off", "low"], authoritative: false }],
      "a harness it does not know": [[findHarnessOption(catalog, "gone"), "opus"], { levels: [], authoritative: false }],
    } as Record<string, [Parameters<typeof effortOffer>, ReturnType<typeof effortOffer>]>,
    (asked) => effortOffer(...asked),
  );
  table(
    {
      "an agent of one's own starts from the first model, at medium": [{ harness: "claude", model: null, effort: null }, { harness: "claude", model: "opus", effort: "medium" }],
      "or from the one it had": [{ ...opus, effort: "max" }, { harness: "claude", model: "opus", effort: "max" }],
      "with no medium, no effort": [{ ...opus, model: "haiku" }, { harness: "claude", model: "haiku", effort: null }],
      "a harness that lists nothing": [{ harness: "gone", model: null, effort: null }, { harness: "gone", model: null, effort: null }],
    } as Record<string, [Agent, Agent]>,
    (from) => customDefaults(catalog, from),
  );
  table({ none: [0, "no model listed"], one: [1, "1 model"], many: [23, "23 models"] }, modelCount);
  const now = new Date("2026-10-19T10:00:00.000Z");
  table(
    {
      now: ["2026-10-19T09:59:30.000Z", "probed just now"],
      minutes: ["2026-10-19T09:48:00.000Z", "probed 12 min ago"],
      hours: ["2026-10-19T07:00:00.000Z", "probed 3 h ago"],
      days: ["2026-10-16T10:00:00.000Z", "probed 3 d ago"],
      never: [null, "not probed"],
    } as Record<string, [string | null, string]>,
    (at) => probedAgo(at, now),
  );
});

it("a node keeps a model and an effort for each harness, and shows those of the one it runs on", () => {
  const kept = { claude: { model: "opus", effort: "high" }, pi: { model: "union" } };
  table(
    {
      "no choice: the harness everyone has": [{ harnesses: kept }, ["opus", "high"]],
      "its own harness": [{ pin_harness: "pi", harnesses: kept, effort: "low" }, ["union", null]],
      "an empty choice is none": [{ pin_harness: "", harnesses: kept }, ["opus", "high"]],
      "a harness it never set": [{ pin_harness: "opencode", harnesses: kept, model: "opus" }, [null, null]],
      nothing: [{}, [null, null]],
    } as Record<string, [Parameters<typeof foldNodeIntoHarnesses>[0], (string | null)[]]>,
    (node) => (({ model, effort }) => [model!, effort!])(foldHarnessOntoNode(node)),
  );
  table(
    {
      "its model goes to its harness, the others stay": [{ pin_harness: "pi", harnesses: kept, model: "gpt", effort: "low" }, { claude: kept.claude, pi: { model: "gpt", effort: "low" } }],
      "without a choice, to the one everyone has": [{ effort: "low" }, { claude: { effort: "low" } }],
      "only a model": [{ model: "opus" }, { claude: { model: "opus" } }],
      "cleared, its line goes": [{ pin_harness: "pi", harnesses: kept, model: null, effort: "" }, { claude: kept.claude }],
      "the last one cleared, nothing is left": [{ harnesses: { claude: { model: "opus" } } }, undefined],
      "empty lines are not written": [{ pin_harness: "pi", harnesses: { claude: { model: "", effort: "" }, opencode: { effort: "max" } }, model: "gpt" }, { opencode: { effort: "max" }, pi: { model: "gpt" } }],
    } as Record<string, [Parameters<typeof foldNodeIntoHarnesses>[0], ReturnType<typeof foldNodeIntoHarnesses>]>,
    foldNodeIntoHarnesses,
  );
});
