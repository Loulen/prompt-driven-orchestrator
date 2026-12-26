import { act, cleanup, renderHook } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { contributionElementId, DEFAULT_APPEARANCE, ELEMENT_DEFAULTS, withElement, type Appearance } from "../lib/appearance";
import { hasSecondLine, RUN_ROW_SECOND_LINE } from "../run/model/runRowElements";
import { resetExtensions } from "../shared/extensions/store";
import { resetToasts, useToasts } from "../shared/ui/toast";
import { fakeDaemon, later, settle, Status, type FakeDaemon } from "../test/daemon";
import { anExtension, at, serveExtensions } from "../test/extension";
import { initAppearance, resetAppearance, syncAppearance, updateAppearance, useAppearance } from "./useAppearance";
import { useChatBrief } from "./useChatBrief";
import { useCompactNodes } from "./useCompactNodes";
import { useCssColor } from "./useCssColor";
import { AppearancePreviewContext, elementMarks, useAppearancePreview, useElementMarks, useElementShown, type AppearancePreview } from "./useElementMarks";
import { useNodePanelMode } from "./useNodePanelMode";
import { useStatusPalette } from "./useStatusPalette";
import { initTheme, useTheme } from "./useTheme";

const root = document.documentElement;
let daemon: FakeDaemon;
beforeEach(() => {
  localStorage.clear();
  resetAppearance();
  resetToasts();
  daemon = fakeDaemon({ "GET /actors/me/appearance": { appearance: null }, "PUT /actors/me/appearance": ({ body }: { body: object }) => ({ appearance: body }) });
});
afterEach(() => {
  cleanup();
  resetAppearance();
  resetExtensions();
  localStorage.clear();
  root.style.cssText = "";
  for (const name of ["data-theme", "data-mode", "data-status-palette"]) root.removeAttribute(name);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** What the page wears: the Theme, the mode, and the palette for colour-blind people. */
const painted = () => ["data-theme", "data-mode", "data-status-palette"].map((name) => root.getAttribute(name)).filter(Boolean).join(" ");
/** What this browser keeps of it. */
const kept = () => Object.fromEntries(Object.entries({ ...localStorage }).map(([key, value]) => [key.replace("pdo.ui.", ""), value]));
/** What the daemon was told. */
const written = () => daemon.asked(/^PUT/).map((line) => JSON.parse(line.replace("PUT /actors/me/appearance ", "")));
const elsewhere = (key: string | null) => act(() => void window.dispatchEvent(new StorageEvent("storage", { key })));
const change = (over: Partial<Appearance>) => act(() => updateAppearance((appearance) => ({ ...appearance, ...over })));

it("the page wears this browser's copy at once, then the person's own from the daemon, which the browser keeps", async () => {
  localStorage.setItem("pdo.ui.theme", "classic");
  localStorage.setItem("pdo.ui.mode", "light");
  expect(initTheme()).toEqual({ theme: "classic", mode: "light" });
  expect([painted(), daemon.asked()]).toEqual(["classic light", []]);
  const { result } = renderHook(() => useAppearance());
  expect(result.current).toEqual({ ...DEFAULT_APPEARANCE, theme: "classic", mode: "light" });

  daemon.on("GET /actors/me/appearance", { appearance: { version: 1, compact_nodes: true, colour_blind_status: true, elements: { "runs.list.cost": true } } });
  await act(() => syncAppearance());
  expect(result.current).toEqual({ theme: "acogni", mode: "dark", colourBlindStatus: true, compactNodes: true, elements: { "runs.list.cost": true } });
  expect([painted(), kept(), written()]).toEqual(["acogni dark colour-blind", { theme: "acogni", mode: "dark", colourBlindStatus: "true", compactNodes: "true", "appearance.elements": "{\"runs.list.cost\":true}" }, []]);
  // The same answer again: nobody is told, and nothing is written.
  const shown = result.current;
  await act(() => syncAppearance());
  expect([result.current === shown, written()]).toEqual([true, []]);

  change({ colourBlindStatus: false });
  await settle();
  expect([painted(), kept(), written()]).toEqual([
    "acogni dark",
    { theme: "acogni", mode: "dark", compactNodes: "true", "appearance.elements": "{\"runs.list.cost\":true}" },
    [{ version: 1, elements: { "runs.list.cost": true }, compact_nodes: true }],
  ]);
  // A daemon that does not answer, or says nothing of this person: what the browser has stays, and is told.
  daemon.down = true;
  await act(() => syncAppearance());
  expect([painted(), result.current.compactNodes]).toEqual(["acogni dark", true]);
  daemon.down = false;
  daemon.on("GET /actors/me/appearance", { appearance: null });
  await act(() => syncAppearance());
  expect(written()).toEqual([{ version: 1, elements: { "runs.list.cost": true }, compact_nodes: true }, { version: 1, elements: { "runs.list.cost": true }, compact_nodes: true }]);
});

it("follows another tab of the browser, whether the page was set up before or after its screens were drawn", () => {
  const { result } = renderHook(() => useAppearance());
  localStorage.setItem("pdo.ui.mode", "light");
  elsewhere("pdo.ui.mode");
  expect([result.current.mode, painted()]).toEqual(["light", "acogni light"]);
  act(() => void initAppearance());
  localStorage.setItem("pdo.ui.mode", "dark");
  elsewhere("pdo.ui.mode");
  expect([result.current.mode, painted()]).toEqual(["dark", "acogni dark"]);
});

it("the system's own mode counts only for a browser that kept « System » from an old version; a value nobody knows is the default", () => {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: query !== "(prefers-color-scheme: dark)" }));
  const opens = (stored: Record<string, string>) => {
    localStorage.clear();
    for (const [key, value] of Object.entries(stored)) localStorage.setItem(`pdo.ui.${key}`, value);
    resetAppearance();
    const { theme, mode } = renderHook(() => useTheme()).result.current;
    return [theme, mode, renderHook(() => useCompactNodes()).result.current.compactNodes];
  };
  expect([opens({}), opens({ theme: "system" }), opens({ theme: "sepia", mode: "dusk", compactNodes: "1" }), opens({ compactNodes: "true" })]).toEqual([
    ["acogni", "dark", false], ["acogni", "light", false], ["acogni", "dark", false], ["acogni", "dark", true],
  ]);
});

it("a change shows at once everywhere, and is written once the last one is, only the latest of those that waited", async () => {
  initAppearance();
  const { result } = renderHook(() => ({ ...useTheme(), ...useCompactNodes(), palette: useStatusPalette(), brief: useChatBrief(), panel: useNodePanelMode() }));
  const other = renderHook(() => useAppearance()).result;
  const first = later({});
  daemon.on("PUT /actors/me/appearance", first.answer);
  const gestures: [string, () => void][] = [
    ["Classic", () => result.current.setTheme("classic")], ["the other mode", () => result.current.toggleMode()], ["and back", () => result.current.toggleMode()], ["light", () => result.current.setMode("light")],
    ["compact nodes", () => result.current.setCompactNodes(true)], ["the switch of the command field", () => result.current.toggleCompactNodes()],
    ["colour-blind", () => result.current.palette.setColourBlindStatus(true)], ["the brief in the chat", () => result.current.brief.setShown(true)],
    ["nodes open on Conversation", () => result.current.panel.setMode("conversation")], ["the same again", () => result.current.panel.setMode("conversation")],
  ];
  const states = gestures.map(([what, gesture]) => {
    act(gesture);
    const { theme, mode, compactNodes, palette, brief, panel } = result.current;
    expect(other.current).toMatchObject({ theme, mode, compactNodes, colourBlindStatus: palette.colourBlindStatus });
    return `${what}: ${painted()}${compactNodes ? ", compact" : ""}${brief.shown ? ", brief" : ""}, ${panel.mode}`;
  });
  expect(states).toEqual([
    "Classic: classic dark, terminal",
    "the other mode: classic light, terminal",
    "and back: classic dark, terminal",
    "light: classic light, terminal",
    "compact nodes: classic light, compact, terminal",
    "the switch of the command field: classic light, terminal",
    "colour-blind: classic light colour-blind, terminal",
    "the brief in the chat: classic light colour-blind, brief, terminal",
    "nodes open on Conversation: classic light colour-blind, brief, conversation",
    "the same again: classic light colour-blind, brief, conversation",
  ]);
  await settle();
  expect(written()).toEqual([{ version: 1, elements: {}, theme: "classic" }]);
  daemon.on("PUT /actors/me/appearance", {});
  first.release();
  await settle();
  expect(written().slice(1)).toEqual([{ version: 1, elements: { "run.chat.brief": true, "run.node.conversation": true }, theme: "classic", dark_mode: false, colour_blind_status: true }]);
  expect(kept()).toEqual({ theme: "classic", mode: "light", compactNodes: "false", colourBlindStatus: "true", "appearance.elements": "{\"run.chat.brief\":true,\"run.node.conversation\":true}" });
});

it("what the daemon answers never undoes a change made meanwhile, here or in another tab", async () => {
  initAppearance();
  const { result } = renderHook(() => useAppearance());
  const meanwhile = async (gesture: () => void) => {
    const old = later({ appearance: { version: 1, elements: {} } });
    daemon.on("GET /actors/me/appearance", old.answer);
    const sync = syncAppearance();
    await settle();
    gesture();
    old.release();
    await act(() => sync);
    return [result.current.theme, result.current.mode, painted()];
  };
  expect(await meanwhile(() => change({ theme: "classic" }))).toEqual(["classic", "dark", "classic dark"]);
  expect(await meanwhile(() => {
    localStorage.setItem("pdo.ui.mode", "light");
    elsewhere("pdo.ui.mode");
  })).toEqual(["classic", "light", "classic light"]);
  // Another tab's change is that tab's to write; a key that is none of ours changes nothing.
  expect(written()).toHaveLength(1);
  localStorage.setItem("pdo.ui.appearance.elements", JSON.stringify({ "runs.list.cost": true }));
  elsewhere("another.key");
  const seen = [result.current.elements];
  elsewhere("pdo.ui.appearance.elements");
  seen.push(result.current.elements);
  localStorage.clear();
  elsewhere(null);
  seen.push(result.current.elements);
  expect([seen, painted(), written().length]).toEqual([[{}, { "runs.list.cost": true }, {}], "acogni dark", 1]);
});

it("a change the daemon refused is said once, in its words, kept, and written again at the next occasion before anything is read", async () => {
  initAppearance();
  const { result } = renderHook(() => ({ toasts: useToasts((s) => s.toasts), appearance: useAppearance() }));
  const said = () => result.current.toasts.map((toast) => toast.message);
  daemon.on("PUT /actors/me/appearance", new Status(400, { error: "unknown theme" }));
  change({ theme: "classic" });
  await settle();
  change({ mode: "light" });
  await settle();
  // One message for each of the two changes.
  expect([said(), written().length, painted(), kept().theme]).toEqual([["unknown theme", "unknown theme"], 2, "classic light", "classic"]);
  daemon.on("PUT /actors/me/appearance", {});
  await act(() => syncAppearance());
  expect([written().at(-1), daemon.asked(/^GET/)]).toEqual([{ version: 1, elements: {}, theme: "classic", dark_mode: false }, []]);
  // Saved now: the next one reads the daemon again.
  daemon.on("GET /actors/me/appearance", { appearance: { version: 1, elements: {}, theme: "classic", dark_mode: false } });
  await act(() => syncAppearance());
  expect([daemon.asked(/^GET/).length, written().length]).toEqual([1, 3]);
  // A daemon that is down loses nothing either.
  act(() => updateAppearance((appearance) => ({ ...appearance, theme: "acogni" })));
  await settle();
  daemon.down = true;
  change({ compactNodes: true });
  await settle();
  daemon.down = false;
  daemon.on("PUT /actors/me/appearance", {});
  await act(() => syncAppearance());
  expect(written().at(-1)).toEqual({ version: 1, elements: {}, dark_mode: false, compact_nodes: true });
});

it("an element is drawn, left out, or shown as a ghost while its switch points to it", async () => {
  const [cost, trigger] = ["runs.list.cost", "runs.list.trigger"]; // hidden and shown by default
  const marks = (preview: AppearancePreview | null, appearance = DEFAULT_APPEARANCE) => [cost, trigger].map((id) => elementMarks(appearance, preview, id, ELEMENT_DEFAULTS));
  const flipped = withElement(withElement(DEFAULT_APPEARANCE, cost, true, ELEMENT_DEFAULTS), trigger, false, ELEMENT_DEFAULTS);
  const drawn = {
    page: marks(null), "page, changed": marks(null, flipped), preview: marks({ pointed: null, sample: false }),
    "a hidden one pointed at": marks({ pointed: cost, sample: false }), "a shown one pointed at": marks({ pointed: trigger, sample: true }),
  };
  expect(drawn).toEqual({
    page: [null, {}],
    "page, changed": [{}, null],
    preview: [null, { "data-element": "runs.list.trigger" }],
    "a hidden one pointed at": [{ "data-element": "runs.list.cost", "data-pointed": true, "data-ghost": true }, { "data-element": "runs.list.trigger" }],
    "a shown one pointed at": [null, { "data-element": "runs.list.trigger", "data-pointed": true }],
  });

  // An extension's own, hidden until asked for.
  serveExtensions(daemon, [anExtension("demo", [at("run/item", "decoration", "quiet", { hidden_by_default: true }), at("run/item", "decoration", "loud")])], { demo: { quiet: () => null, loud: () => null } });
  const ids = ["quiet", "loud"].map((id) => contributionElementId("runs.list", `demo:${id}`));
  let preview: AppearancePreview | null = null;
  const { result, rerender } = renderHook(() => ({ marks: useElementMarks(), shown: useElementShown(), preview: useAppearancePreview() }), {
    wrapper: ({ children }: { children: ReactNode }) => createElement(AppearancePreviewContext.Provider, { value: preview }, children),
  });
  await settle();
  /** Each one, then whether a Run's row has a second line for it. */
  const core = RUN_ROW_SECOND_LINE.map((element) => element.id);
  const seen = () => [...ids.map((id) => [result.current.shown(id), result.current.marks(id)]), hasSecondLine((id) => !core.includes(id) && result.current.shown(id), [ids[0]])];
  const states = [seen()];
  act(() => updateAppearance((appearance) => withElement(appearance, ids[0], true, { [ids[0]]: false })));
  states.push(seen());
  act(() => updateAppearance((appearance) => withElement(appearance, ids[0], false, { [ids[0]]: false })));
  preview = { pointed: ids[0], sample: true };
  rerender();
  states.push(seen());
  expect(states).toEqual([
    [[false, null], [true, {}], false],
    [[true, {}], [true, {}], true],
    [[false, { "data-element": "runs.list.ext.demo:quiet", "data-pointed": true, "data-ghost": true }], [true, { "data-element": "runs.list.ext.demo:loud" }], false],
  ]);
  expect(result.current.preview).toBe(preview);
});

it("a colour read for a drawing is read again when the page changes its look", () => {
  root.style.setProperty("--primary", "#10b981");
  const { result } = renderHook(() => useCssColor());
  const readers = [result.current];
  const seen = [result.current("--primary")];
  root.style.setProperty("--primary", "#03714f");
  change({ theme: "classic" });
  readers.push(result.current);
  seen.push(result.current("--primary"));
  expect([seen, new Set(readers).size]).toEqual([["#10b981", "#03714f"], 2]);
});
