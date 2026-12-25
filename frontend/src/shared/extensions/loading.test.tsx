/** From `GET /ext` to the interfaces in place: what is loaded, what is refused, and what the bundles share with the page (ADR-0081). */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { render } from "@testing-library/react";
import * as React from "react";
import * as ReactDOM from "react-dom";
import * as JsxRuntime from "react/jsx-runtime";
import * as Y from "yjs";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, later, settle, Status, type FakeDaemon } from "../../test/daemon";
import { anExtension } from "../../test/extension";
import { seen } from "../../test/seen";
import type { ExtensionEntry } from "../generated/ExtensionEntry";
import ExtensionBanner from "./ExtensionBanner";
import { hostReactMajor, shareWithExtensions } from "./shared";
import { bundleUrlOf, resetExtensions, setBundleLoader, useExtensionsStore } from "./store";
import { extensionUiModule } from "./uiModule";
import { UI_MODULE_MAJOR } from "./uiModuleVersion";

let daemon: FakeDaemon;
let imported: string[];
beforeEach(() => {
  daemon = fakeDaemon();
  imported = [];
  setBundleLoader(async (url, version) => {
    imported.push(bundleUrlOf(url, version));
    if (url.includes("broken")) throw new Error("no such file");
    return { from: url, version };
  });
  vi.spyOn(console, "warn").mockImplementation(() => {});
});
afterEach(() => {
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
const store = () => useExtensionsStore.getState();
const shown = () => store().extensions.map(({ entry, status, module }) => `${entry.id} ${status}${module ? ` ${module.version}` : ""}`);
const version = (entry: ExtensionEntry, v: string) => ({ ...entry, version: v });

it("imports the interface of each extension, but one built for another React or another module, and says which", async () => {
  const react = hostReactMajor();
  expect(React.version.split(".")[0]).toBe(String(react));
  daemon.on("GET /ext", [
    anExtension("notes"),
    { id: "bare", name: "Bare", version: "0.1.0" },
    anExtension("old", [], { react_major: react - 1 }),
    anExtension("next", [], { ui_module_major: UI_MODULE_MAJOR + 1 }),
    anExtension("same", [], { ui_module_major: UI_MODULE_MAJOR, bundle_url: "/ext/same/ui.js?x=1" }),
    anExtension("broken"),
  ]);
  const { container } = render(<ExtensionBanner />);
  await settle();
  expect([shown(), imported, store().loaded]).toEqual([
    ["notes ready 1.0.0", "bare no-ui", "old incompatible", "next incompatible", "same ready 1.0.0", "broken failed"],
    ["/ext/notes/ui.js?v=1.0.0", "/ext/same/ui.js?x=1&v=1.0.0", "/ext/broken/ui.js?v=1.0.0"],
    true,
  ]);
  expect(seen(container)).toEqual([
    `<info> The interface of the extension Old was not loaded: it was built for React ${react - 1}, and the app runs React ${react}. Rebuild the extension against React ${react}.`,
    `<info> The interface of the extension Next was not loaded: it was built for the extension UI module ${UI_MODULE_MAJOR + 1}, and the app runs version ${UI_MODULE_MAJOR}. Rebuild the extension against pdo-extension-api ${UI_MODULE_MAJOR}.`,
  ]);
});

it("follows what is installed: a new version is imported again, the others stay as they are, a daemon that fails changes nothing", async () => {
  const [notes, other] = [anExtension("notes"), anExtension("other")];
  const steps: unknown[] = [];
  const reload = async (answer: unknown) => {
    daemon.on("GET /ext", answer);
    imported.length = 0;
    const before = store().extensions;
    void (steps.length ? store().reload() : store().load());
    await settle();
    steps.push([shown(), [...imported], store().extensions.filter((e) => before.includes(e)).map((e) => e.entry.id)]);
  };
  await reload([notes]); // as the page starts
  await reload([notes, other]);
  await reload([version(notes, "2.0.0"), other]);
  await reload(new Status(500));
  await reload({ not: "a list" });
  await reload([other]);
  expect(steps).toEqual([
    [["notes ready 1.0.0"], ["/ext/notes/ui.js?v=1.0.0"], []],
    [["notes ready 1.0.0", "other ready 1.0.0"], ["/ext/other/ui.js?v=1.0.0"], ["notes"]],
    [["notes ready 2.0.0", "other ready 1.0.0"], ["/ext/notes/ui.js?v=2.0.0"], ["other"]],
    [["notes ready 2.0.0", "other ready 1.0.0"], [], ["notes", "other"]],
    [["notes ready 2.0.0", "other ready 1.0.0"], [], ["notes", "other"]],
    [["other ready 1.0.0"], [], ["other"]],
  ]);
});

it("asks once however many screens need them, and runs without extension on a daemon that has none", async () => {
  const { container } = render(<><ExtensionBanner /><ExtensionBanner /></>);
  await settle();
  expect([daemon.asked(), store().extensions, store().loaded, container.innerHTML]).toEqual([["GET /ext"], [], true, ""]);
});

it("an answer that comes after a reset is left out", async () => {
  const slow = later([anExtension("notes")]);
  daemon.on("GET /ext", slow.answer);
  void store().load();
  await settle();
  resetExtensions();
  setBundleLoader(async (url) => (imported.push(url), {}));
  slow.release();
  await settle();
  expect([imported, store().extensions, store().started, store().loaded]).toEqual([[], [], false, false]);
});

it("the bundles get the page's own copies of React, yjs and @pdo/extension-ui, every export of them", async () => {
  shareWithExtensions(extensionUiModule);
  const root = join(__dirname, "../../..");
  const { imports } = JSON.parse(/<script type="importmap">([\s\S]*?)<\/script>/.exec(readFileSync(join(root, "index.html"), "utf8"))![1]);
  expect(imports).toMatchObject({ yjs: "/shared/yjs.js", "@pdo/extension-ui": "/shared/pdo-extension-ui.js" });
  /** The names a bundle would import that are not the page's own. React's copies leave its private names out. */
  const apart = async (file: string, own: object, whole = true) => {
    const shim: Record<string, unknown> = await import(`../../../public/shared/${file}.js`);
    const names = new Set([...Object.keys(shim), ...(whole ? Object.keys(own) : [])]);
    return [...names].filter((name) => name !== "default" && (!shim[name] || shim[name] !== (own as typeof shim)[name]));
  };
  expect([
    await apart("react", React, false),
    await apart("react-dom", ReactDOM, false),
    await apart("react-jsx-runtime", JsxRuntime),
    await apart("yjs", Y),
    await apart("pdo-extension-ui", extensionUiModule),
  ]).toEqual([[], [], [], [], []]);
});
