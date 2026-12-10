import { beforeEach, describe, expect, it } from "vitest";
import {
  contributionElementId,
  DEFAULT_APPEARANCE,
  deviationCount,
  effectiveDefaults,
  ELEMENT_DEFAULTS,
  ELEMENTS_STORAGE_KEY,
  fromDocument,
  isChanged,
  isVisible,
  nodePanelMode,
  chatBriefShown,
  withChatBrief,
  readLocalCopy,
  resetToDefaults,
  toDocument,
  withElement,
  withNodePanelMode,
  writeLocalCopy,
  type Appearance,
} from "./appearance";

beforeEach(() => localStorage.clear());

describe("the Apparence module", () => {
  it("defaults to Acogni, dark, the standard status palette, detailed cards and no deviation", () => {
    expect(DEFAULT_APPEARANCE).toEqual({
      theme: "acogni",
      mode: "dark",
      colourBlindStatus: false,
      compactNodes: false,
      elements: {},
    });
    expect(fromDocument({ version: 1, elements: {} })).toEqual(DEFAULT_APPEARANCE);
  });

  it("writes only the deviations, and reads them back", () => {
    expect(toDocument(DEFAULT_APPEARANCE)).toEqual({ version: 1, elements: {} });
    const mine: Appearance = {
      theme: "classic",
      mode: "light",
      colourBlindStatus: true,
      compactNodes: true,
      elements: { "runs.list.cost": true },
    };
    const document = toDocument(mine);
    expect(document).toEqual({
      version: 1,
      theme: "classic",
      dark_mode: false,
      colour_blind_status: true,
      compact_nodes: true,
      elements: { "runs.list.cost": true },
    });
    expect(fromDocument(document)).toEqual(mine);
  });

  it("reads a Theme it does not know as the default one, and drops a non-boolean deviation", () => {
    const read = fromDocument({ version: 2, theme: "tomorrow", dark_mode: null, elements: { a: true, b: "no" as unknown as boolean } });
    expect(read.theme).toBe("acogni");
    expect(read.mode).toBe("dark");
    expect(read.elements).toEqual({ a: true });
  });

  it("reads an element from its deviation, else its default, else shown", () => {
    const defaults = { "runs.list.cost": false, "runs.list.pipeline": true };
    const a = { ...DEFAULT_APPEARANCE, elements: { "runs.list.cost": true } };
    expect(isVisible(a, "runs.list.cost", defaults)).toBe(true);
    expect(isVisible(a, "runs.list.pipeline", defaults)).toBe(true);
    expect(isVisible(DEFAULT_APPEARANCE, "runs.list.cost", defaults)).toBe(false);
    // An extension's contribution: shown by default.
    expect(isVisible(DEFAULT_APPEARANCE, "runs.list.ext.test:mark", defaults)).toBe(true);
  });

  it("keeps a deviation only while it differs from the default", () => {
    const defaults = { "runs.list.cost": false };
    const shown = withElement(DEFAULT_APPEARANCE, "runs.list.cost", true, defaults);
    expect(shown.elements).toEqual({ "runs.list.cost": true });
    expect(withElement(shown, "runs.list.cost", false, defaults).elements).toEqual({});
  });

  it("holds the core's « less loaded » defaults of the Runs list", () => {
    const shown = (id: string) => isVisible(DEFAULT_APPEARANCE, `runs.list.${id}`, ELEMENT_DEFAULTS);
    expect(["trigger", "pipeline", "duration"].filter(shown)).toEqual(["trigger", "pipeline", "duration"]);
    expect(["child-pills", "node-pips", "parent", "cost"].filter(shown)).toEqual([]);
    // Every core element of every surface has its default.
    expect(Object.keys(ELEMENT_DEFAULTS).every((id) => /^(runs\.list|run\.canvas|run\.info|run\.node|run\.chat|triggers\.list|pipelines\.list)\.[a-z-]+$/.test(id))).toBe(true);
  });

  it("opens a node's panel on the Terminal by default; Conversation is the one deviation it stores", () => {
    expect(nodePanelMode(DEFAULT_APPEARANCE)).toBe("terminal");
    const conversation = withNodePanelMode(DEFAULT_APPEARANCE, "conversation");
    expect(nodePanelMode(conversation)).toBe("conversation");
    expect(toDocument(conversation).elements).toEqual({ "run.node.conversation": true });
    expect(nodePanelMode(fromDocument(toDocument(conversation)))).toBe("conversation");
    expect(withNodePanelMode(conversation, "terminal").elements).toEqual({});
  });

  it("hides the brief in the Mode Chat's thread by default; showing it is the one deviation it stores (CORE-489)", () => {
    expect(chatBriefShown(DEFAULT_APPEARANCE)).toBe(false);
    const shown = withChatBrief(DEFAULT_APPEARANCE, true);
    expect(chatBriefShown(shown)).toBe(true);
    expect(toDocument(shown).elements).toEqual({ "run.chat.brief": true });
    expect(chatBriefShown(fromDocument(toDocument(shown)))).toBe(true);
    expect(withChatBrief(shown, false).elements).toEqual({});
  });

  it("names an extension contribution `<surface>.ext.<extension>:<contribution>`, shown by default", () => {
    const id = contributionElementId("runs.list", "test:badge");
    expect(id).toBe("runs.list.ext.test:badge");
    expect(isVisible(DEFAULT_APPEARANCE, id, ELEMENT_DEFAULTS)).toBe(true);
    const hidden = withElement(DEFAULT_APPEARANCE, id, false, ELEMENT_DEFAULTS);
    expect(hidden.elements).toEqual({ [id]: false });
    expect(isChanged(hidden, id)).toBe(true);
  });

  it("stores only what the user touched, against the core's defaults", () => {
    const shown = withElement(DEFAULT_APPEARANCE, "runs.list.cost", true, ELEMENT_DEFAULTS);
    expect(shown.elements).toEqual({ "runs.list.cost": true });
    expect(isChanged(shown, "runs.list.cost")).toBe(true);
    expect(isChanged(shown, "runs.list.pipeline")).toBe(false);
    expect(withElement(shown, "runs.list.cost", false, ELEMENT_DEFAULTS).elements).toEqual({});
    expect(withElement(DEFAULT_APPEARANCE, "runs.list.pipeline", true, ELEMENT_DEFAULTS).elements).toEqual({});
    expect(resetToDefaults(withElement(shown, "runs.list.pipeline", false, ELEMENT_DEFAULTS)).elements).toEqual({});
  });

  it("reads an extension's contribution declared hidden by default as a default of the core", () => {
    const id = contributionElementId("runs.list", "test:quiet");
    const defaults = effectiveDefaults([id]);
    expect(defaults).toEqual({ ...ELEMENT_DEFAULTS, [id]: false });
    // Hidden without a deviation.
    expect(isVisible(DEFAULT_APPEARANCE, id, defaults)).toBe(false);
    // Shown: a deviation, kept, from the default « Hidden ».
    const shown = withElement(DEFAULT_APPEARANCE, id, true, defaults);
    expect(shown.elements).toEqual({ [id]: true });
    expect(isVisible(shown, id, defaults)).toBe(true);
    expect(isChanged(shown, id)).toBe(true);
    expect(deviationCount(shown)).toBe(1);
    // Back to its default: the deviation goes.
    expect(withElement(shown, id, false, defaults).elements).toEqual({});
    // « Reset to defaults » hides it again.
    expect(isVisible(resetToDefaults(shown), id, defaults)).toBe(false);
    // The core's defaults are untouched.
    expect(effectiveDefaults([])).toEqual(ELEMENT_DEFAULTS);
  });

  it("keeps a deviation on an element nobody knows any more", () => {
    const stored = { version: 1, elements: { "runs.list.ext.gone:mark": false } };
    const read = fromDocument(stored);
    expect(read.elements).toEqual({ "runs.list.ext.gone:mark": false });
    const changed = withElement(read, "runs.list.cost", true, { "runs.list.cost": false });
    expect(toDocument(changed).elements).toEqual({ "runs.list.ext.gone:mark": false, "runs.list.cost": true });
  });

  it("counts and resets Compact nodes and the elements, never the Theme, the mode nor the palette", () => {
    const mine: Appearance = {
      theme: "classic",
      mode: "light",
      colourBlindStatus: true,
      compactNodes: true,
      elements: { "runs.list.cost": true },
    };
    expect(deviationCount(mine)).toBe(2);
    expect(deviationCount({ ...DEFAULT_APPEARANCE, theme: "classic", colourBlindStatus: true })).toBe(0);
    expect(resetToDefaults(mine)).toEqual({
      theme: "classic",
      mode: "light",
      colourBlindStatus: true,
      compactNodes: false,
      elements: {},
    });
  });

  it("migrates the values this browser held", () => {
    localStorage.setItem("pdo.ui.theme", "classic");
    localStorage.setItem("pdo.ui.mode", "light");
    localStorage.setItem("pdo.ui.compactNodes", "true");
    localStorage.setItem("pdo.ui.colourBlindStatus", "true");
    expect(readLocalCopy()).toEqual({
      theme: "classic",
      mode: "light",
      colourBlindStatus: true,
      compactNodes: true,
      elements: {},
    });
    // A value of before 2.68 is migrated on the way, as the theme script does.
    localStorage.clear();
    localStorage.setItem("pdo.ui.theme", "light");
    expect(readLocalCopy(true)).toEqual({ ...DEFAULT_APPEARANCE, mode: "light" });
  });

  it("keeps its local copy under the keys the theme script reads", () => {
    writeLocalCopy({
      theme: "classic",
      mode: "light",
      colourBlindStatus: true,
      compactNodes: true,
      elements: { "runs.list.cost": true },
    });
    expect(localStorage.getItem("pdo.ui.theme")).toBe("classic");
    expect(localStorage.getItem("pdo.ui.mode")).toBe("light");
    expect(localStorage.getItem("pdo.ui.colourBlindStatus")).toBe("true");
    expect(localStorage.getItem("pdo.ui.compactNodes")).toBe("true");
    expect(JSON.parse(localStorage.getItem(ELEMENTS_STORAGE_KEY)!)).toEqual({ "runs.list.cost": true });
    expect(readLocalCopy().elements).toEqual({ "runs.list.cost": true });
    writeLocalCopy(DEFAULT_APPEARANCE);
    expect(localStorage.getItem(ELEMENTS_STORAGE_KEY)).toBeNull();
    expect(localStorage.getItem("pdo.ui.colourBlindStatus")).toBeNull();
    localStorage.setItem(ELEMENTS_STORAGE_KEY, "{not json");
    expect(readLocalCopy().elements).toEqual({});
  });
});
