import { fireEvent } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { table } from "../test/table";
import { resolveInfoTab, shouldCloseInfoOnTabChange, toggleInfoTab } from "./infoPanelReconcile";
import { dismissOverlaysAside, dismissTransientOverlays, registerTransientOverlay } from "./overlays";
import { panelHotkey } from "./panelCollapse";
import { MOUNT_FIT_WINDOW_MS, paneResizeAction, reframeOnPaneResize } from "./paneResizeViewport";
import { defaultPaneSizes, PANE_BOUNDS, restorePaneSizes, type PaneSizes } from "./paneSizes";
import { pageAuthorNode, rightPaneCollapsed, rightPaneOwner, type RightPaneContentInputs, type RightPaneInputs } from "./rightPaneOwner";
import { handleSelectionKeydown } from "./selectionKeys";
import { handleUndoRedoKeydown } from "./undoRedoHotkeys";

afterEach(() => {
  document.body.innerHTML = "";
});

it("gives the right pane to one view: the page, the info panel, the Trigger, the tab, then the node", () => {
  const owner = (...on: (keyof RightPaneInputs)[]) =>
    rightPaneOwner({ triggerSelected: false, infoPanelOpen: false, hasEditTab: false, ...Object.fromEntries(on.map((name) => [name, true])) });
  table(
    {
      nothing: [[], "selectedNode"],
      "a tab": [["hasEditTab"], "editTab"],
      "a Trigger": [["triggerSelected"], "trigger"],
      "a Trigger over the tab a Run left open": [["triggerSelected", "hasEditTab"], "trigger"],
      "the info panel": [["infoPanelOpen"], "info"],
      "the info panel over a tab": [["infoPanelOpen", "hasEditTab"], "info"],
      "the info panel over a Trigger": [["infoPanelOpen", "triggerSelected"], "info"],
      "the info panel over both": [["infoPanelOpen", "triggerSelected", "hasEditTab"], "info"],
      "a page over everything": [["pageOpen", "infoPanelOpen", "triggerSelected", "hasEditTab"], "page"],
      "a page that keeps its node's panel": [["pageOpen", "pageKeepsNode", "hasEditTab"], "editTab"],
      "the info panel over such a page": [["pageOpen", "pageKeepsNode", "infoPanelOpen"], "info"],
    } as Record<string, [(keyof RightPaneInputs)[], string]>,
    (on) => owner(...on),
  );

  // A page a node of the Run shown mounted without a guide keeps that node's panel.
  const page = { run_id: "r1", node_id: "ask", guide: null };
  table(
    {
      "its own Run": [[page, "r1"], "ask"],
      "an empty guide": [[{ ...page, guide: [] }, "r1"], "ask"],
      "a guide": [[{ ...page, guide: [{}] }, "r1"], null],
      "another Run": [[page, "r2"], null],
      "no Run": [[page, null], null],
      "mounted by no Run, none shown": [[{ ...page, run_id: null }, null], null],
      "mounted by the Run, not by a node": [[{ ...page, node_id: null }, "r1"], null],
      "no page": [[null, "r1"], null],
    } as Record<string, [Parameters<typeof pageAuthorNode>, string | null]>,
    (at) => pageAuthorNode(...at),
  );

  const empty: RightPaneContentInputs = { owner: "editTab", selectionKind: "none", runPanelShown: false, legacyHasContent: false };
  table(
    {
      "a pipeline, nothing selected": [{}, true],
      "a pipeline, a node": [{ selectionKind: "node" }, false],
      "a pipeline, an arrow": [{ selectionKind: "edge" }, false],
      "a pipeline, a loop": [{ selectionKind: "region" }, false],
      "a pipeline, a note": [{ selectionKind: "note" }, false],
      "a Run, nothing selected": [{ runPanelShown: true }, false],
      "a Run, the Run selected": [{ runPanelShown: true, selectionKind: "run" }, false],
      "a Run not loaded yet": [{ selectionKind: "run" }, true],
      "the info panel, nothing selected": [{ owner: "info" }, false],
      "a Trigger": [{ owner: "trigger" }, false],
      "the home screen": [{ owner: "selectedNode" }, true],
      "a node or an archived Run without a tab": [{ owner: "selectedNode", legacyHasContent: true }, false],
      "a page and its guide": [{ owner: "page", guideShown: true }, false],
      "a page, its guide folded": [{ owner: "page", guideShown: false, runPanelShown: true, legacyHasContent: true }, true],
      "a page without a guide": [{ owner: "page", runPanelShown: true, legacyHasContent: true }, true],
    } as Record<string, [Partial<RightPaneContentInputs>, boolean]>,
    (input) => rightPaneCollapsed({ ...empty, ...input }),
  );
});

it("keeps the info panel on the pipeline it describes, and on a tab it has", () => {
  const rekey = { from: "demo", to: "renamed" };
  table(
    {
      "another pipeline": [["a", "b"], true],
      "another one that differs after an @": [["long-pipeline-name@one", "long-pipeline-name@two"], true],
      "another Run of the same pipeline": [["__run__A", "__run__B"], true],
      "the first tab": [[null, "__run__b"], true],
      "no tab any more": [["a", null], true],
      "the same tab": [["a", "a"], false],
      "still no tab": [[null, null], false],
      "a version of the pipeline": [["flow", "__version__flow@2"], false],
      "another version": [["__version__flow@2", "__version__flow@1"], false],
      "back from a version": [["__version__flow@2", "flow"], false],
      "a version of a pipeline whose name has an @": [["a@b", "__version__a@b@3"], false],
      "from a version to another pipeline": [["__version__flow@2", "other"], true],
      "the same tab under its new name": [["demo", "renamed", rekey], false],
      "another tab after a renaming": [["renamed", "other", rekey], true],
      "a tab that was already there, not the renamed one": [["other", "renamed", rekey], true],
      "back to a tab of the old name": [["demo", "other", rekey], true],
    } as Record<string, [[string | null, string | null, typeof rekey?], boolean]>,
    ([prevTabId, nextTabId, rekey]) => {
      expect(shouldCloseInfoOnTabChange({ prevTabId, nextTabId, rekey, infoOpen: false })).toBe(false);
      return shouldCloseInfoOnTabChange({ prevTabId, nextTabId, rekey, infoOpen: true });
    },
  );

  const tabs = ["info", "diff", "repositories", "manager", "yaml", "versions"] as const;
  const shown = (ctx: Parameters<typeof resolveInfoTab>[1]) => tabs.filter((tab) => resolveInfoTab(tab, ctx) === tab);
  expect({
    pipeline: shown({ hasRun: false }),
    "pipeline with a history": shown({ hasRun: false, hasVersions: true }),
    Run: shown({ hasRun: true }),
    "Run without a repository": shown({ hasRun: true, noDiff: true }),
  }).toEqual({
    pipeline: ["info", "yaml"],
    "pipeline with a history": ["info", "yaml", "versions"],
    Run: ["info", "diff", "repositories", "manager", "yaml"],
    "Run without a repository": ["info", "repositories", "manager", "yaml"],
  });
  expect(tabs.map((tab) => resolveInfoTab(tab, { hasRun: false }))).toEqual(["info", "info", "info", "info", "yaml", "info"]);
  expect(resolveInfoTab("diff", { hasRun: true, noDiff: true })).toBe("info");

  expect(toggleInfoTab({ open: false, tab: "yaml" })).toEqual({ open: true, tab: "info" });
  expect(toggleInfoTab({ open: true, tab: "manager" })).toEqual({ open: false, tab: "manager" });
});

it("sizes the side panels in pixels, the canvas taking the rest", () => {
  /** In CSS pixels of a window `width` wide. */
  const px = (sizes: PaneSizes, width: number) => {
    expect(sizes.left + sizes.center + sizes.right).toBeCloseTo(100, 5);
    return [sizes.left, sizes.center, sizes.right].map((pct) => Math.round((pct / 100) * width));
  };
  expect(PANE_BOUNDS).toEqual({ left: { min: 200, max: 480 }, right: { min: 240, max: 720 } });
  table(
    { "1280 px at 120 %": [1067, [260, 407, 400]], "wide": [1920, [260, 1260, 400]], "narrow: a third for the canvas": [600, [156, 204, 240]] },
    (width) => px(defaultPaneSizes(width), width),
  );
  const fixed = { left: 20, center: 55, right: 25 };
  expect([defaultPaneSizes(0), defaultPaneSizes(NaN), restorePaneSizes({ left: 30, center: 30, right: 40 }, 1200, 0)]).toEqual([fixed, fixed, fixed]);
  expect(defaultPaneSizes(1067)).toEqual({ left: 24.37, center: 38.14, right: 37.49 });

  const share = (left: number, center: number, right: number): PaneSizes => {
    const all = left + center + right;
    return { left: (left / all) * 100, center: (center / all) * 100, right: (right / all) * 100 };
  };
  table(
    {
      "a wider window": [[share(300, 540, 360), 1200, 1600], [300, 940, 360]],
      "another UI scale: fewer pixels in the same window": [[defaultPaneSizes(1440), 1440, 1200], [260, 540, 400]],
      "widths out of bounds": [[share(100, 1100, 800), 2000, 2000], [200, 1080, 720]],
      "both side panels at their maximum, as dragged": [[share(480, 240, 720), 1440, 1440], [480, 240, 720]],
      "the same in a narrower window: the canvas keeps its pixels": [[share(480, 240, 720), 1440, 1200], [384, 240, 576]],
      "a canvas over a third keeps a third": [[share(400, 640, 400), 1440, 1000], [330, 340, 330]],
      "a canvas dragged to nothing: 5 % of the window": [[share(480, 0, 720), 1200, 1200], [456, 60, 684]],
    } as Record<string, [Parameters<typeof restorePaneSizes>, number[]]>,
    ([saved, savedWidth, width]) => px(restorePaneSizes(saved, savedWidth, width), width),
  );
  for (const unknown of [null, 0]) expect(restorePaneSizes({ left: 15, center: 60, right: 25 }, unknown, 1067)).toEqual(defaultPaneSizes(1067));
});

it("keeps the graph in sight when the right pane folds or unfolds", () => {
  // From a canvas 1400 px wide to 800, unless said otherwise; 600 px high.
  const card = (x: number, y = 100) => ({ x, y, width: 200, height: 100 });
  const graph = (x: number, width = 500) => ({ x, y: 0, width, height: 100 });
  type Case = [view: [x: number, y: number, zoom: number], selected?: ReturnType<typeof card> | null, graph?: ReturnType<typeof card> | null, widths?: [number, number]];
  table(
    {
      "the centre stays the centre": [[[100, 50, 1]], [-200, 50, 1]],
      "the pane folds back": [[[-200, 50, 0.5], null, null, [800, 1400]], [100, 50, 0.5]],
      "a selected card still in sight": [[[100, 0, 1], card(300)], [-200, 0, 1]],
      "a card in the top left corner is in sight": [[[300, 0, 1], card(0, 0)], [0, 0, 1]],
      "a card in the bottom right corner is in sight": [[[300, 0, 1], card(600, 500)], [0, 0, 1]],
      "in sight, near that corner, zoomed out": [[[0, 0, 0.5], card(1960, 1090)], [-300, 0, 0.5]],
      "a card under the pane is centred": [[[200, 0, 1], card(1000)], [-700, 150, 1]],
      "a card off to the left": [[[100, 0, 1], card(100)], [200, 150, 1]],
      "a card above": [[[300, 0, 1], card(100, -10)], [200, 260, 1]],
      "a card below": [[[300, 0, 1], card(100, 501)], [200, -251, 1]],
      "a card under the pane, zoomed out": [[[0, 0, 0.5], card(3000, 0)], [-1150, 275, 0.5]],
      "no further left than the graph's edge": [[[100, 0, 1], null, graph(0)], [0, 0, 1]],
      "a graph already cut on the left does not move": [[[-50, 0, 1], null, graph(0)], [-50, 0, 1]],
      "a centred graph moves the whole half": [[[450, 0, 1], null, graph(0)], [150, 0, 1]],
      "the graph's edge at the zoom shown": [[[-100, 0, 0.5], null, graph(400, 1000)], [-200, 0, 0.5]],
      "no bound when the pane folds back": [[[0, 0, 1], null, graph(0), [800, 1400]], [300, 0, 1]],
    } as Record<string, [Case, number[]]>,
    ([[x, y, zoom], selected = null, all = null, [from, to] = [1400, 800]]) => {
      const view = reframeOnPaneResize({ x, y, zoom }, from, to, 600, selected, all);
      return [view.x + 0, view.y + 0, view.zoom];
    },
  );

  const later = MOUNT_FIT_WINDOW_MS;
  table(
    {
      "the first measure while the canvas opens": [{ prevWidth: null, msSinceMount: 40 }, "fit"],
      "the first measure, later": [{ prevWidth: null }, null],
      "the first measure, of nothing": [{ prevWidth: null, width: 0, msSinceMount: 0 }, null],
      "a change while the canvas opens": [{ msSinceMount: 40 }, "fit"],
      "the same with the pane": [{ msSinceMount: later - 1, paneToggled: true }, "fit"],
      "no change while the canvas opens": [{ width: 1358, msSinceMount: 0, paneToggled: true }, null],
      "a hidden canvas": [{ width: 0, msSinceMount: 0 }, null],
      "a canvas that was hidden": [{ prevWidth: 0, paneToggled: true }, null],
      "the pane, the view moved by the reader": [{ paneToggled: true }, "reframe"],
      "the pane, the view as it was fitted": [{ paneToggled: true, viewFitted: true }, "fit"],
      "a drag or a resized window": [{}, null],
      "the same, the view as it was fitted": [{ viewFitted: true }, null],
    } as Record<string, [Partial<Parameters<typeof paneResizeAction>[0]>, string | null]>,
    (at) => paneResizeAction({ prevWidth: 1358, width: 958, msSinceMount: later, paneToggled: false, ...at }),
  );
});

/** A page with a field of each kind, a button, and a button in a dialog. */
function page() {
  document.body.innerHTML = `<input><textarea></textarea><select></select><div contenteditable="true" tabindex="0"></div><button id="plain"></button>
    <div role="dialog"><button id="dialog"></button></div><div role="alertdialog"><button id="alert"></button></div>`;
  const at = (selector: string) => document.querySelector<HTMLElement>(selector)!;
  at("[contenteditable]").contentEditable = "true"; // jsdom does not read the attribute
  return at;
}
const FIELDS = ["input", "textarea", "select", "[contenteditable]"];

it("folds a side panel with `[` and `]`, except while the key means something else", () => {
  const at = page();
  const press = (init: KeyboardEventInit, on = "#plain") => {
    let side: string | null | undefined;
    const listen = (e: KeyboardEvent) => (side = panelHotkey(e));
    window.addEventListener("keydown", listen, { once: true });
    fireEvent.keyDown(at(on), init);
    return side;
  };
  table(
    {
      "[": [{ key: "[" }, "left"],
      "]": [{ key: "]" }, "right"],
      "another key": [{ key: "a" }, null],
      "AltGr on Windows": [{ key: "[", ctrlKey: true, altKey: true }, "left"],
      "AltGr as the browser says it": [{ key: "]", altKey: true, modifierAltGraph: true }, "right"],
      Ctrl: [{ key: "[", ctrlKey: true }, null],
      Alt: [{ key: "[", altKey: true }, null],
      Meta: [{ key: "]", metaKey: true }, null],
      "Meta with AltGr": [{ key: "]", metaKey: true, ctrlKey: true, altKey: true }, null],
      "a held key": [{ key: "[", repeat: true }, null],
    } as Record<string, [KeyboardEventInit, string | null]>,
    (init) => press(init),
  );
  expect([...FIELDS, "#dialog", "#alert"].map((on) => press({ key: "[" }, on))).toEqual([null, null, null, null, null, null]);

  // Nothing has the focus: the key goes to the page itself.
  let side: string | null = null;
  document.addEventListener("keydown", (e) => (side = panelHotkey(e)), { once: true });
  fireEvent.keyDown(document, { key: "[" });
  expect(side).toBe("left");

  const handled = (e: Event) => e.preventDefault();
  at("#plain").addEventListener("keydown", handled);
  expect(press({ key: "[" })).toBeNull();
  at("#plain").removeEventListener("keydown", handled);
  // An open modal takes every key, wherever the focus is.
  at("[role=dialog]").setAttribute("aria-modal", "true");
  expect(press({ key: "]" })).toBeNull();
  at("[role=dialog]").remove();
  expect(press({ key: "]" })).toBe("right");
});

it("undoes and redoes with the keyboard, and leaves a focused field its own undo", () => {
  const at = page();
  const press = (init: KeyboardEventInit) => {
    const done: string[] = [];
    const listen = (e: KeyboardEvent) => handleUndoRedoKeydown(e, () => done.push("undo"), () => done.push("redo"));
    window.addEventListener("keydown", listen, { once: true });
    const left = fireEvent.keyDown(document.body, init);
    return [...done, left ? "left to the browser" : "kept"].join(", ");
  };
  table(
    {
      "Ctrl+Z": [{ key: "z", ctrlKey: true }, "undo, kept"],
      "Cmd+Z": [{ key: "z", metaKey: true }, "undo, kept"],
      "Ctrl+Shift+Z": [{ key: "z", ctrlKey: true, shiftKey: true }, "redo, kept"],
      "the Z some layouts send with Shift": [{ key: "Z", ctrlKey: true, shiftKey: true }, "redo, kept"],
      "Ctrl+Y": [{ key: "y", ctrlKey: true }, "redo, kept"],
      "Z alone": [{ key: "z" }, "left to the browser"],
      "another key with Ctrl": [{ key: "x", ctrlKey: true }, "left to the browser"],
    },
    press,
  );
  for (const field of FIELDS) {
    at(field).focus();
    expect(document.activeElement).toBe(at(field));
    expect(press({ key: "z", ctrlKey: true })).toBe("left to the browser");
  }
  at("#plain").focus();
  expect(press({ key: "z", ctrlKey: true })).toBe("undo, kept");
});

it("selects, clears and deletes the rows of a list with the keyboard", () => {
  const at = page();
  // jsdom does not say it.
  Object.defineProperty(at("[contenteditable]"), "isContentEditable", { value: true });
  const press = (init: KeyboardEventInit, on = "#plain", { visibleIds = ["a", "b"], hasSelection = true } = {}) => {
    const done: string[] = [];
    const listen = (e: Event) =>
      handleSelectionKeydown(e as unknown as Parameters<typeof handleSelectionKeydown>[0], {
        tab: "runs",
        visibleIds,
        hasSelection,
        selectVisible: (tab, ids) => done.push(`select ${tab} ${ids}`),
        clear: (tab) => done.push(`clear ${tab}`),
        onBulkDelete: () => done.push("delete"),
      });
    document.body.addEventListener("keydown", listen, { once: true });
    const left = fireEvent.keyDown(at(on), init);
    return [...done, left ? "left to the browser" : "kept"].join(", ");
  };
  const none = { hasSelection: false };
  expect({
    "Ctrl+A": press({ key: "a", ctrlKey: true }),
    "Cmd+A, in capitals": press({ key: "A", metaKey: true }),
    "Ctrl+A, nothing selected yet": press({ key: "a", ctrlKey: true }, "#plain", none),
    "Ctrl+A, no row": press({ key: "a", ctrlKey: true }, "#plain", { visibleIds: [] }),
    "A alone": press({ key: "a" }),
    Escape: press({ key: "Escape" }),
    "Escape, nothing selected": press({ key: "Escape" }, "#plain", none),
    Delete: press({ key: "Delete" }),
    "Delete, nothing selected": press({ key: "Delete" }, "#plain", none),
  }).toEqual({
    "Ctrl+A": "select runs a,b, kept",
    "Cmd+A, in capitals": "select runs a,b, kept",
    "Ctrl+A, nothing selected yet": "select runs a,b, kept",
    "Ctrl+A, no row": "left to the browser",
    "A alone": "left to the browser",
    Escape: "clear runs, left to the browser",
    "Escape, nothing selected": "left to the browser",
    Delete: "delete, kept",
    "Delete, nothing selected": "left to the browser",
  });
  for (const field of ["input", "textarea", "[contenteditable]"])
    for (const init of [{ key: "a", ctrlKey: true }, { key: "Escape" }, { key: "Delete" }]) expect(press(init, field)).toBe("left to the browser");
});

it("clears what floats over the app: all of it, or only what hides the next gesture", () => {
  const closed: string[] = [];
  const picker = document.createElement("div");
  const row = picker.appendChild(document.createElement("button"));
  const skills = document.createElement("div");
  document.body.append(picker, skills);
  const off: Record<string, () => void> = {};
  const open = (name: string, root?: () => Element | null) =>
    (off[name] = registerTransientOverlay(() => {
      closed.push(name);
      off[name](); // it unmounts, and leaves the list while the list is read
    }, root));
  const all = () => {
    open("viewer");
    open("picker", () => picker);
    open("skills", () => skills);
    open("gone", () => null);
  };

  dismissTransientOverlays();
  expect(closed).toEqual([]);
  all();
  dismissTransientOverlays();
  expect(closed.splice(0)).toEqual(["viewer", "picker", "skills", "gone"]);
  dismissTransientOverlays();
  expect(closed).toEqual([]);

  // The next step points into the picker: only the other one that says where it is folds.
  all();
  dismissOverlaysAside([document.body, row]);
  expect(closed.splice(0)).toEqual(["skills"]);
  dismissOverlaysAside([]);
  expect(closed.splice(0)).toEqual(["picker"]);
  dismissTransientOverlays();
  expect(closed).toEqual(["viewer", "gone"]);
});
