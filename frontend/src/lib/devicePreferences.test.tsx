import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import ThemeSection from "../settings/components/settingsSurface/ThemeSection";
import { SETTINGS_CATEGORIES } from "../settings/model/settingsCategories";
import { table } from "../test/table";
import * as appearance from "./appearance";
import { DEFAULT_APPEARANCE, ELEMENT_DEFAULTS, type Appearance } from "./appearance";
import { loadDismissed, saveDismissed } from "./dismissedBanners";
import { loadPageModePreference, NARROW_MAX_WIDTH, pageModeFor, savePageModePreference } from "./pageMode";
import { readPanelCollapsed, savePanelCollapsed } from "./panelCollapse";
import { applyStatusPalette, loadColourBlindStatus, saveColourBlindStatus } from "./statusPalette";
import { applyThemeChoice, currentMode, loadThemeChoice, saveMode, saveTheme, systemPrefersDark } from "./theme";
import * as tours from "./tourMemory";
import * as prefs from "./uiPrefs";
import { DEFAULT_UI_SCALE, initUiScale, loadUiScale, setUiScale, uiZoom } from "./uiScale";

const root = document.documentElement;
/** What the browser keeps. */
const kept = () => Object.fromEntries(Object.keys(localStorage).sort().map((key) => [key, localStorage.getItem(key)]));
const keep = (values: Record<string, string>) => {
  localStorage.clear();
  for (const [key, value] of Object.entries(values)) localStorage.setItem(key, value);
};
/** Private mode, a full disk: the store refuses. */
const refuse = (...methods: ("getItem" | "setItem" | "removeItem" | "key")[]) => {
  const spies = methods.map((method) =>
    vi.spyOn(Object.getPrototypeOf(localStorage) as Storage, method).mockImplementation(() => {
      throw new Error("refused");
    }),
  );
  return () => spies.forEach((spy) => spy.mockRestore());
};

beforeEach(() => localStorage.clear());
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  localStorage.clear();
  act(() => setUiScale(DEFAULT_UI_SCALE));
  for (const name of ["data-theme", "data-mode", "data-status-palette"]) root.removeAttribute(name);
  root.style.colorScheme = "";
});

it("keeps each preference of the browser under its key, and reads the default when it cannot", () => {
  /** Its key, its reader, its writer, its default, the values it takes with what is stored, and stored values that mean nothing. */
  type Preference = [key: string, load: () => unknown, save: (value: never) => void, byDefault: unknown, values: [unknown, string | null][], unknown: string[]];
  const collapsed = (panel: "runs" | "path" | "detail"): Preference => [
    `pdo.ui.collapsed.${panel}`,
    () => readPanelCollapsed(panel) ?? false,
    (on) => savePanelCollapsed(panel, on),
    false,
    [[true, "1"], [false, null]],
    ["sideways", "true"],
  ];
  const all: Preference[] = [
    ["pdo.ui.tabsDisabled", prefs.loadTabsDisabled, prefs.saveTabsDisabled, false, [[true, "true"], [false, "false"]], ["not json{", '"true"', "1"]],
    ["pdo.ui.childRunsExpanded", prefs.loadChildRunsExpanded, prefs.saveChildRunsExpanded, true, [[false, "false"], [true, "true"]], ["not json{", '"false"', "0"]],
    ["pdo.ui.wiringGridFeedback", prefs.loadWiringGridFeedback, prefs.saveWiringGridFeedback, "dots", [["none", '"none"'], ["dots", '"dots"'], ["lines", '"lines"']], ["not json", '"sparkles"']],
    ["pdo.ui.wiringGridSize", prefs.loadWiringGridSize, prefs.saveWiringGridSize, "M", [["S", '"S"'], ["M", '"M"'], ["L", '"L"']], ["not json", '"XL"']],
    ["pdo.ui.nodeDurationMode", prefs.loadNodeDurationMode, prefs.saveNodeDurationMode, "total", [["active", '"active"'], ["total", '"total"']], ["not json{", '"waiting"']],
    ["pdo.ui.transcriptOrder", prefs.loadTranscriptOrder, prefs.saveTranscriptOrder, "newest-first", [["oldest-first", '"oldest-first"'], ["newest-first", '"newest-first"']], ["not json{", '"sideways"']],
    ["pdo.ui.collapsedRunGroups", prefs.loadCollapsedRunGroups, prefs.saveCollapsedRunGroups, [], [[["project:p1", "/code/api"], '["project:p1","/code/api"]']], ["not json{", '{"project:p1":true}', "[3]"]],
    ["pdo.ui.pageMode", loadPageModePreference, savePageModePreference, null, [["chat", "chat"], ["canvas", "canvas"]], ["sideways"]],
    ["pdo.ui.colourBlindStatus", loadColourBlindStatus, saveColourBlindStatus, false, [[true, "true"], [false, null]], ["1"]],
    ["pdo.banner.dismissed.p1", () => loadDismissed("p1"), (ids) => saveDismissed("p1", ids), new Set(), [[new Set(["fanout:a", "fanout:b"]), '["fanout:a","fanout:b"]']], ["not json{", '{"a":true}', '["ok",7]']],
    ["pdo.tour.offered", tours.loadTourOffered, tours.markTourOffered, false, [[true, "1"]], ["yes"]],
    collapsed("runs"),
    collapsed("path"),
    collapsed("detail"),
  ];
  const read = ([key, load, save, , values, unknown]: Preference) => {
    localStorage.clear();
    const byDefault = load();
    const written = values.map(([value]) => {
      save(value as never);
      expect(Object.keys(kept()).filter((k) => k !== key)).toEqual([]);
      return [load(), kept()[key] ?? null];
    });
    const readBack = unknown.map((value) => (keep({ [key]: value }), load()));
    localStorage.clear();
    save(values[0][0] as never);
    const allow = refuse("getItem");
    const unreadable = load();
    allow();
    localStorage.clear();
    const allowWrites = refuse("setItem");
    save(values[0][0] as never);
    allowWrites();
    return { byDefault, written, readBack, unreadable, refused: kept() };
  };
  expect(Object.fromEntries(all.map((p) => [p[0], read(p)]))).toEqual(
    Object.fromEntries(
      all.map(([key, , , byDefault, values, unknown]) => [key, { byDefault, written: values, readBack: unknown.map(() => byDefault), unreadable: byDefault, refused: {} }]),
    ),
  );

  // What a list holds beside keys is dropped; each pipeline has its own list; a panel tells « no answer » from « open ».
  keep({ "pdo.ui.collapsedRunGroups": '["project:p1",3]' });
  expect(prefs.loadCollapsedRunGroups()).toEqual(["project:p1"]);
  saveDismissed("p1", new Set(["fanout:a"]));
  expect(loadDismissed("p2")).toEqual(new Set());
  expect(readPanelCollapsed("runs")).toBe(false);
  const allow = refuse("getItem", "removeItem");
  expect(readPanelCollapsed("runs")).toBeNull();
  expect(() => (savePanelCollapsed("runs", false), saveColourBlindStatus(false))).not.toThrow();
  allow();

  // Without a choice, the width of the screen decides between Chat and Canvas.
  expect([pageModeFor("chat", 1920), pageModeFor("canvas", 360)]).toEqual(["chat", "canvas"]);
  expect([390, NARROW_MAX_WIDTH, NARROW_MAX_WIDTH + 1, 1440].map((width) => pageModeFor(null, width))).toEqual(["chat", "chat", "canvas", "canvas"]);
  expect(NARROW_MAX_WIDTH).toBe(768);
});

it("reads the Theme and the mode of the browser, and migrates what it kept before 2.68", () => {
  const T = "pdo.ui.theme";
  const M = "pdo.ui.mode";
  /** `theme mode`, then what the browser keeps. */
  const load = ([values, osDark]: [Record<string, string>, boolean?]) => {
    keep(values);
    const { theme, mode } = loadThemeChoice(osDark);
    return [`${theme} ${mode}`, kept()];
  };
  table(
    {
      "nothing kept, nothing written": [[{}, false], ["acogni dark", {}]],
      "both kept": [[{ [T]: "classic", [M]: "light" }], ["classic light", { [T]: "classic", [M]: "light" }]],
      "the Theme alone": [[{ [T]: "classic" }], ["classic dark", { [T]: "classic" }]],
      "the mode alone": [[{ [M]: "light" }], ["acogni light", { [M]: "light" }]],
      "a Theme it does not know": [[{ [T]: "solarized", [M]: "light" }], ["acogni light", { [T]: "acogni", [M]: "light" }]],
      "a mode it does not know": [[{ [T]: "classic", [M]: "dim" }], ["classic dark", { [T]: "classic", [M]: "dark" }]],
      "light, from before": [[{ [T]: "light" }, true], ["acogni light", { [T]: "acogni", [M]: "light" }]],
      "dark, from before": [[{ [T]: "dark" }, false], ["acogni dark", { [T]: "acogni", [M]: "dark" }]],
      "from before, over a mode": [[{ [T]: "dark", [M]: "light" }], ["acogni dark", { [T]: "acogni", [M]: "dark" }]],
      "system, on a dark OS": [[{ [T]: "system" }, true], ["acogni dark", { [T]: "acogni", [M]: "dark" }]],
      "system, on a light OS": [[{ [T]: "system" }, false], ["acogni light", { [T]: "acogni", [M]: "light" }]],
    } as Record<string, [Parameters<typeof load>[0], unknown]>,
    load,
  );
  // The migration is over: the OS no longer decides.
  expect(loadThemeChoice(true)).toEqual({ theme: "acogni", mode: "light" });

  localStorage.clear();
  for (const theme of ["acogni", "classic"] as const)
    for (const mode of ["dark", "light"] as const) {
      saveTheme(theme);
      saveMode(mode);
      expect(loadThemeChoice()).toEqual({ theme, mode });
      applyThemeChoice({ theme, mode });
      expect([root.getAttribute("data-theme"), root.getAttribute("data-mode"), root.style.colorScheme, currentMode()]).toEqual([theme, mode, mode, mode]);
    }
  expect(kept()).toEqual({ [T]: "classic", [M]: "light" });
  let allow = refuse("getItem");
  expect(loadThemeChoice()).toEqual({ theme: "acogni", mode: "dark" });
  allow();
  keep({ [T]: "light" });
  allow = refuse("setItem");
  expect(loadThemeChoice()).toEqual({ theme: "acogni", mode: "light" });
  expect(() => (saveTheme("classic"), saveMode("light"))).not.toThrow();
  allow();

  // The mode painted, dark when the page says none it knows.
  root.setAttribute("data-mode", "sepia");
  expect(currentMode()).toBe("dark");
  root.removeAttribute("data-mode");
  expect(currentMode()).toBe("dark");
  applyStatusPalette(true);
  expect(root.getAttribute("data-status-palette")).toBe("colour-blind");
  applyStatusPalette(false);
  expect(root.hasAttribute("data-status-palette")).toBe(false);

  // What the OS asks for, dark when it does not say.
  const os = (matchMedia: unknown) => (vi.stubGlobal("matchMedia", matchMedia), systemPrefersDark());
  expect([
    os((query: string) => ({ matches: query === "(prefers-color-scheme: dark)" })),
    os(() => ({ matches: false })),
    os(undefined),
    os(() => {
      throw new Error("not supported");
    }),
  ]).toEqual([true, false, true, true]);
});

const mine: Appearance = { theme: "classic", mode: "light", colourBlindStatus: true, compactNodes: true, elements: { "runs.list.cost": true } };

it("sends the daemon only what differs from the default Apparence, and keeps a copy in the browser", () => {
  const { fromDocument, readLocalCopy, toDocument, writeLocalCopy } = appearance;
  expect(DEFAULT_APPEARANCE).toEqual({ theme: "acogni", mode: "dark", colourBlindStatus: false, compactNodes: false, elements: {} });
  expect(toDocument(DEFAULT_APPEARANCE)).toEqual({ version: 1, elements: {} });
  const document = { version: 1, theme: "classic", dark_mode: false, colour_blind_status: true, compact_nodes: true, elements: { "runs.list.cost": true } };
  expect(toDocument(mine)).toEqual(document);
  table(
    {
      "a new Actor": [{ version: 1, elements: {} }, DEFAULT_APPEARANCE],
      "every field": [document, mine],
      "dark, written": [{ ...document, dark_mode: true }, { ...mine, mode: "dark" }],
      "from a later version": [
        { version: 2, theme: "tomorrow", dark_mode: null, elements: { "runs.list.ext.gone:mark": false, b: "no" as unknown as boolean } },
        { ...DEFAULT_APPEARANCE, elements: { "runs.list.ext.gone:mark": false } },
      ],
      "elements that are not a table": [{ version: 1, elements: [true] as never }, DEFAULT_APPEARANCE],
    },
    fromDocument,
  );

  writeLocalCopy(mine);
  const copy = {
    "pdo.ui.appearance.elements": '{"runs.list.cost":true}',
    "pdo.ui.colourBlindStatus": "true",
    "pdo.ui.compactNodes": "true",
    "pdo.ui.mode": "light",
    "pdo.ui.theme": "classic",
  };
  expect(kept()).toEqual(copy);
  expect([...appearance.LOCAL_COPY_KEYS].sort()).toEqual(Object.keys(copy));
  expect(readLocalCopy()).toEqual(mine);
  writeLocalCopy(DEFAULT_APPEARANCE);
  expect(kept()).toEqual({ "pdo.ui.compactNodes": "false", "pdo.ui.mode": "dark", "pdo.ui.theme": "acogni" });
  expect(readLocalCopy()).toEqual(DEFAULT_APPEARANCE);
  for (const elements of ["{not json", "[true]", '"x"', "null"]) {
    keep({ "pdo.ui.appearance.elements": elements, "pdo.ui.theme": "system" });
    expect(readLocalCopy(false)).toEqual({ ...DEFAULT_APPEARANCE, mode: "light" });
  }
  const allow = refuse("getItem", "setItem", "removeItem");
  expect(() => writeLocalCopy(mine)).not.toThrow();
  expect(readLocalCopy()).toEqual(DEFAULT_APPEARANCE);
  allow();

  // Two Apparences are the same whatever the order of their elements.
  const two = { ...mine, elements: { a: true, b: false } };
  table(
    {
      itself: [mine, true],
      "the Theme": [{ ...mine, theme: "acogni" }, false],
      "the mode": [{ ...mine, mode: "dark" }, false],
      "the status colours": [{ ...mine, colourBlindStatus: false }, false],
      "Compact nodes": [{ ...mine, compactNodes: false }, false],
      "an element the other way": [{ ...mine, elements: { "runs.list.cost": false } }, false],
      "another element": [{ ...mine, elements: { "runs.list.parent": true } }, false],
      "an element more": [{ ...mine, elements: { ...mine.elements, "runs.list.parent": true } }, false],
    } as Record<string, [Appearance, boolean]>,
    (other) => appearance.sameAppearance(mine, other),
  );
  expect(appearance.sameAppearance(two, { ...two, elements: { b: false, a: true } })).toBe(true);
});

it("shows the elements a surface shows by default, and keeps only what the user changed", () => {
  const { chatBriefShown, isChanged, isVisible, nodePanelMode, withElement } = appearance;
  const hidden = Object.keys(ELEMENT_DEFAULTS).filter((id) => !isVisible(DEFAULT_APPEARANCE, id, ELEMENT_DEFAULTS));
  expect(hidden).toEqual([
    "runs.list.child-pills",
    "runs.list.node-pips",
    "runs.list.parent",
    "runs.list.cost",
    "run.canvas.agent",
    "run.canvas.iteration",
    "run.canvas.isolation",
    "run.info.note",
    "run.info.status",
    "run.info.sessions",
    "run.info.graph",
    "triggers.list.last",
    "triggers.list.overlap",
    "run.node.conversation",
    "run.chat.brief",
  ]);
  expect(Object.keys(ELEMENT_DEFAULTS).filter((id) => !hidden.includes(id))).toEqual(
    [
      "runs.list: trigger external-source pipeline duration",
      "run.canvas: elapsed cost loop profile",
      "run.info: harness repo sandbox runner started trigger external-source source duration changes cost",
      "triggers.list: pipeline next guard",
      "pipelines.list: version draft modified validation",
    ].flatMap((line) => {
      const [surface, elements] = line.split(": ");
      return elements.split(" ").map((element) => `${surface}.${element}`);
    }),
  );

  // Two contributions of extensions: one shown by default, one its extension hides.
  const badge = appearance.contributionElementId("runs.list", "test:badge");
  const quiet = appearance.contributionElementId("runs.list", "test:quiet");
  expect([badge, quiet]).toEqual(["runs.list.ext.test:badge", "runs.list.ext.test:quiet"]);
  const defaults = appearance.effectiveDefaults([quiet]);
  expect(defaults).toEqual({ ...ELEMENT_DEFAULTS, [quiet]: false });
  expect(appearance.effectiveDefaults([])).toEqual(ELEMENT_DEFAULTS);
  const says = (from: Appearance, id: string) => `${isVisible(from, id, defaults) ? "shown" : "hidden"}${isChanged(from, id) ? ", changed" : ""}`;
  for (const [id, byDefault] of [["runs.list.cost", false], ["runs.list.pipeline", true], [badge, true], [quiet, false]] as const) {
    const [is, isNot] = byDefault ? ["shown", "hidden"] : ["hidden", "shown"];
    const changed = withElement(DEFAULT_APPEARANCE, id, !byDefault, defaults);
    const back = withElement(changed, id, byDefault, defaults);
    expect({ id, first: says(DEFAULT_APPEARANCE, id), then: says(changed, id), kept: changed.elements, last: says(back, id), gone: back.elements }).toEqual({
      id,
      first: is,
      then: `${isNot}, changed`,
      kept: { [id]: !byDefault },
      last: is,
      gone: {},
    });
    expect([appearance.deviationCount(changed), says(appearance.resetToDefaults(changed), id)]).toEqual([1, is]);
  }
  // A choice on an element nobody knows any more stays.
  const gone = { ...DEFAULT_APPEARANCE, elements: { "runs.list.ext.gone:mark": false } };
  expect(withElement(gone, "runs.list.cost", true, defaults).elements).toEqual({ "runs.list.ext.gone:mark": false, "runs.list.cost": true });

  // Two choices of the page are elements too: the Conversation, and the brief in the chat.
  const conversation = appearance.withNodePanelMode(DEFAULT_APPEARANCE, "conversation");
  const brief = appearance.withChatBrief(DEFAULT_APPEARANCE, true);
  expect([nodePanelMode(DEFAULT_APPEARANCE), nodePanelMode(conversation), conversation.elements]).toEqual(["terminal", "conversation", { "run.node.conversation": true }]);
  expect([chatBriefShown(DEFAULT_APPEARANCE), chatBriefShown(brief), brief.elements]).toEqual([false, true, { "run.chat.brief": true }]);
  expect([appearance.withNodePanelMode(conversation, "terminal"), appearance.withChatBrief(brief, false)]).toEqual([DEFAULT_APPEARANCE, DEFAULT_APPEARANCE]);

  // « Reset to defaults » and its count leave the Theme, the mode and the status colours alone.
  expect([appearance.deviationCount(mine), appearance.deviationCount({ ...mine, compactNodes: false, elements: {} })]).toEqual([2, 0]);
  expect(appearance.resetToDefaults(mine)).toEqual({ ...mine, compactNodes: false, elements: {} });
  expect(appearance.SURFACE_OF_LOCATION).toEqual({
    "run/item": "runs.list",
    "run/item/people": "runs.list",
    "run/info": "run.info",
    "marker/item": "run.canvas",
    "trigger/item": "triggers.list",
    "pipeline/item": "pipelines.list",
  });
});

it("paints the UI scale at boot and at each change made in Settings", () => {
  const zoom = () => [loadUiScale(), root.style.getPropertyValue("--app-zoom"), uiZoom()];
  table({ nothing: ["", 120], unknown: ["95", 120], "not a number": ["big", 120], "100 %": ["100", 100], "110 %": ["110", 110] }, (value) => {
    keep(value ? { "pdo.ui.scale": value } : {});
    const scale = initUiScale();
    expect(zoom()).toEqual([scale, String(scale / 100), scale / 100]);
    return scale;
  });
  const allow = refuse("getItem");
  expect(loadUiScale()).toBe(120);
  allow();

  const theme = SETTINGS_CATEGORIES.flatMap((c) => c.sections).find((s) => s.id === "theme")!;
  render(<ThemeSection section={theme} />);
  const group = screen.getByRole("radiogroup", { name: "UI scale" });
  const scales = () => [...group.querySelectorAll("[role=radio]")].map((r) => `${r.textContent}${r.getAttribute("aria-checked") === "true" ? " chosen" : ""}`);
  expect(scales()).toEqual(["100 %", "110 % chosen", "120 %"]);
  fireEvent.click(screen.getByRole("radio", { name: "100 %" }));
  expect(scales()).toEqual(["100 % chosen", "110 %", "120 %"]);
  expect([zoom(), kept()["pdo.ui.scale"]]).toEqual([[100, "1", 1], "100"]);
  const full = refuse("setItem");
  fireEvent.click(screen.getByRole("radio", { name: "120 %" }));
  expect(scales()).toEqual(["100 %", "110 %", "120 % chosen"]);
  full();
  expect(zoom()).toEqual([100, "1.2", 1.2]); // for this session only
});

it("remembers the tours offered and finished, and draws this browser one identity", () => {
  const { loadToursDone, markTourDone, resetTourMemory, shouldOfferWelcome, tourIdentity, withTourIdentity } = tours;
  table(
    {
      "a new browser on an instance without a Run": [[false, true, 0], true],
      "already asked": [[true, true, 0], false],
      "an instance somebody uses": [[false, true, 3], false],
      "the Runs not read yet": [[false, false, 0], false],
    } as Record<string, [[boolean, boolean, number], boolean]>,
    ([offered, runsLoaded, runCount]) => shouldOfferWelcome({ offered, runsLoaded, runCount }),
  );

  const day = (d: number) => new Date(Date.UTC(2026, 8, d, 10));
  expect(markTourDone("first-pipeline", day(20))).toEqual({ "first-pipeline": "2026-09-20T10:00:00.000Z" });
  markTourDone("first-run", day(21));
  tours.markTourOffered();
  localStorage.setItem("pdo.tour.identity", "k3x9");
  localStorage.setItem("pdo.ui.tabsDisabled", "true");
  localStorage.setItem("pdo.tour.done.overview", ""); // one bad entry costs its own mark only
  expect(loadToursDone()).toEqual({ "first-pipeline": "2026-09-20T10:00:00.000Z", "first-run": "2026-09-21T10:00:00.000Z" });
  let allow = refuse("setItem");
  expect(markTourDone("overview", day(22))).toEqual(loadToursDone());
  allow();
  allow = refuse("key");
  expect(loadToursDone()).toEqual({});
  allow();
  // The reset keeps the identity: the tours' objects on the instance carry it.
  resetTourMemory();
  expect(kept()).toEqual({ "pdo.tour.identity": "k3x9", "pdo.ui.tabsDisabled": "true" });
  allow = refuse("removeItem");
  expect(resetTourMemory).not.toThrow();
  allow();

  expect([withTourIdentity("tour-overview"), withTourIdentity("tour-overview", "p7qa")]).toEqual(["tour-overview-k3x9", "tour-overview-p7qa"]);
  // Drawn once, held for the session when the store refuses it, drawn again over a value that is none.
  for (const start of [{}, { "pdo.tour.identity": "NOT-AN-ID" }, { "pdo.tour.identity": "abcde" }] as Record<string, string>[]) {
    keep(start);
    const id = tourIdentity();
    expect(id).toMatch(/^[0-9a-z]{4}$/);
    expect([tourIdentity(), kept()["pdo.tour.identity"]]).toEqual([id, id]);
  }
  localStorage.clear();
  allow = refuse("setItem", "getItem");
  const session = tourIdentity();
  expect([session.length, tourIdentity()]).toEqual([4, session]);
  allow();
  expect(kept()).toEqual({});
  const drawn = new Set(Array.from({ length: 50 }, tours.drawTourIdentity));
  for (const id of drawn) expect(id).toMatch(/^[0-9a-z]{4}$/);
  expect(drawn.size).toBeGreaterThan(45);
});
