/** The links of the app's address: how each is written, what it names, and what following one does (ADR-0081). */
import { afterEach, expect, it, vi } from "vitest";
import { at, anExtension } from "../../test/extension";
import { table } from "../../test/table";
import * as links from "./deepLink";
import { followInPlace, takeFollowedFrom } from "./linkFollowed";
import { resolveDeepLink, resolveStatsTabLink } from "./resolveDeepLink";
import type { LoadedExtension } from "./store";
import { extensionUiModule } from "./uiModule";

/** Everything the page reads in an address, `null` left out. */
const read = (href: string) => {
  const target = links.parseRunTarget(href);
  const named = {
    page: links.parseDeepLink(href),
    stats: links.parseStatsTabLink(href),
    run: target && [target.runId, target.nodeId, target.iter],
    shown: links.parsePipelineLink(href),
    pipeline: links.parsePipelineNameLink(href),
    inApp: [links.isDeepLink(href) && "extension", links.isRunLink(href) && "run", links.isPipelineLink(href) && "pipeline"].filter(Boolean).join(),
  };
  expect(links.parseRunLink(href)).toBe(target?.runId ?? null);
  return Object.fromEntries(Object.entries(named).filter(([, value]) => value));
};
const page = (extension: string, location: string | null, path = "") => ({ page: { extension, location, path } });

it("reads what an address names, whatever is before its `#`, and nothing in another one", () => {
  const ext = { inApp: "extension" };
  const run = (...target: unknown[]) => ({ run: target, inApp: "run" });
  const pipeline = { inApp: "pipeline" };
  table<string, object>(
    {
      "a page of an extension, on a path": ["#/ext/demo/topbar/end/folder/drafts", { ...page("demo", "topbar/end", "folder/drafts"), ...ext }],
      "its first screen": ["/#/ext/demo/topbar/start", { ...page("demo", "topbar/start"), ...ext }],
      "with the address of the instance": ["http://localhost:6280/#/ext/demo/topbar/start", page("demo", "topbar/start")],
      "of another site": ["https://example.com/#/ext/demo", page("demo", null)],
      "a page of the Settings": ["#/ext/demo/settings/page/deep/inside", { ...page("demo", "settings/page", "deep/inside"), ...ext }],
      "the Settings, which are no page": ["#/ext/demo/settings", { ...page("demo", null, "settings"), ...ext }],
      "a place that only starts like one": ["#/ext/demo/topbar/endless", { ...page("demo", null, "topbar/endless"), ...ext }],
      "no place": ["#/ext/audit/journal", { ...page("audit", null, "journal"), ...ext }],
      "no extension": ["#/ext/", ext],
      "spaces and accents": ["#/ext/demo/topbar/end/page/Doc%20%C3%A9", { ...page("demo", "topbar/end", "page/Doc é"), ...ext }],
      "a tab of Stats": ["#/ext/demo/stats/tab/foo/bar", { ...page("demo", null, "stats/tab/foo/bar"), stats: { extension: "demo", path: "foo/bar" }, ...ext }],
      "its first screen of Stats": ["#/ext/demo/stats/tab/", { ...page("demo", null, "stats/tab/"), stats: { extension: "demo", path: "" }, ...ext }],
      "a path that names Stats": ["#/ext/demo/topbar/end/stats/tab", { ...page("demo", "topbar/end", "stats/tab"), ...ext }],
      "a place that only starts like Stats": ["#/ext/demo/stats/tabs/foo", { ...page("demo", null, "stats/tabs/foo"), ...ext }],
      "a Run": ["#/runs/20261005-171614-2fb5c1b", run("20261005-171614-2fb5c1b", null, null)],
      "a Run, closed by a slash": ["/#/runs/a%20b/", run("a b", null, null)],
      "a node": ["#/runs/r1/nodes/design", run("r1", "design", null)],
      "its second lap": ["#/runs/r1/nodes/design/iter/2", run("r1", "design", 2)],
      "an artifact of a node": ["#/runs/r1/nodes/design/artifacts/out", run("r1", "design", null)],
      "no Run": ["#/runs/", { inApp: "run" }],
      "a slash hidden in the id": ["#/runs/a%2Fb", { inApp: "run" }],
      "another word after the Run": ["#/runs/r1/review", { inApp: "run" }],
      "nodes, but none named": ["#/runs/r1/nodes", { inApp: "run" }],
      "an empty word": ["#/runs/r1//design", { inApp: "run" }],
      "artifacts, but none named": ["#/runs/r1/nodes/design/artifacts", { inApp: "run" }],
      "a lap, but none named": ["#/runs/r1/nodes/design/iter", { inApp: "run" }],
      "lap 0": ["#/runs/r1/nodes/design/iter/0", { inApp: "run" }],
      "a lap that is no number": ["#/runs/r1/nodes/design/iter/two", { inApp: "run" }],
      "a broken escape in a Run": ["#/runs/%E0%A4%A", { inApp: "run" }],
      "a Pipeline by its name": ["#/pipelines/plan%20%26%20ship/", { pipeline: "plan & ship", ...pipeline }],
      "the Pipeline on screen": ["/#/pipelines/instance/delivery", { shown: { scope: "instance", id: "delivery" }, ...pipeline }],
      "no Pipeline": ["#/pipelines/", pipeline],
      "three words": ["#/pipelines/a/b/c", pipeline],
      "a broken escape in a Pipeline": ["#/pipelines/%E0%A4%A", pipeline],
      "another address": ["#/settings", {}],
      "nothing": ["", {}],
    },
    read,
  );
  expect([links.isDeepLink(null), links.isRunLink(undefined), links.isPipelineLink(null)]).toEqual([false, false, false]);
  // No name at all, or the app would look for a Pipeline called « undefined ».
  expect(links.parsePipelineNameLink("#/pipelines/%E0%A4%A")).toBeNull();
});

it("writes each link so that it reads back, and hands an extension the page's own writers", () => {
  const { runLink, nodeLink, pipelineLink } = extensionUiModule;
  const written = {
    page: links.formatDeepLink("demo", "topbar/end", "/page/Doc é"),
    "first screen": links.formatDeepLink("demo", "settings/page"),
    stats: links.formatStatsTabLink("demo", "/delivery pipeline"),
    "stats' first": links.formatStatsTabLink("demo"),
    run: runLink("a b"),
    node: nodeLink("r 1", "x/y"),
    lap: nodeLink("r1", "design", 3),
    pipeline: pipelineLink("100% sûr, a#b?c & team/x"),
    shown: links.formatPipelineLink("my scope", "a b"),
  };
  expect(written).toEqual({
    page: "#/ext/demo/topbar/end/page/Doc%20%C3%A9",
    "first screen": "#/ext/demo/settings/page",
    stats: "#/ext/demo/stats/tab/delivery%20pipeline",
    "stats' first": "#/ext/demo/stats/tab",
    run: "#/runs/a%20b",
    node: "#/runs/r%201/nodes/x%2Fy",
    lap: "#/runs/r1/nodes/design/iter/3",
    pipeline: "#/pipelines/100%25%20s%C3%BBr%2C%20a%23b%3Fc%20%26%20team%2Fx",
    shown: "#/pipelines/my%20scope/a%20b",
  });
  expect([read(written.page).page, read(written.stats).stats, read(written.run).run, read(written.lap).run, read(written.pipeline).pipeline, read(written.shown).shown]).toEqual([
    { extension: "demo", location: "topbar/end", path: "page/Doc é" },
    { extension: "demo", path: "delivery pipeline" },
    ["a b", null, null],
    ["r1", "design", 3],
    "100% sûr, a#b?c & team/x",
    { scope: "my scope", id: "a b" },
  ]);
});

it("a link opens the first page the extension has there, never a panel nor an action, and says why when it cannot", () => {
  const bar = (type: string, id: string) => at("topbar/end", type, id);
  const loaded = (contributions: object[], status: LoadedExtension["status"] = "ready"): LoadedExtension[] => [
    { entry: anExtension("other", [bar("page", "theirs"), at("stats/tab", "tab", "theirs")]), status: "ready", module: { theirs: () => null } },
    { entry: anExtension("demo", contributions as never), status, module: { inbox: () => null, sync: () => null, first: () => null, second: () => null } },
  ];
  const opens = (key: string) => ({ page: { key: `demo:${key}`, extension: "demo", location: "topbar/end", path: "x" } });
  const none = { error: "The extension Demo has no page for this link: it can't be opened." };
  const off = { error: "The interface of the extension Demo is not loaded: this link can't be opened." };
  const absent = { error: "Extension “demo” is not installed: this link can't be opened." };
  const link = { extension: "demo", location: "topbar/end" as const, path: "x" };
  table<LoadedExtension[], object>(
    {
      "a page after a panel and an action": [loaded([bar("panel", "inbox"), bar("action", "sync"), bar("page", "first")]), opens("first")],
      "a page before a panel": [loaded([bar("page", "first"), bar("panel", "inbox")]), opens("first")],
      "two pages": [loaded([bar("page", "second"), bar("page", "first")]), opens("second")],
      "a page its bundle does not export": [loaded([bar("page", "gone"), bar("page", "first")]), opens("first")],
      "a panel and an action only": [loaded([bar("panel", "inbox"), bar("action", "sync")]), none],
      "a page elsewhere": [loaded([at("topbar/start", "page", "first")]), none],
      "an interface that did not load": [loaded([bar("page", "first")], "failed"), off],
      "an extension that is not there": [loaded([]).slice(0, 1), absent],
    },
    (extensions) => resolveDeepLink(link, extensions),
  );
  const pages = loaded([bar("page", "first")]);
  expect(resolveDeepLink({ ...link, location: null }, pages)).toEqual(none);
  table<LoadedExtension[], object>(
    {
      "the first tab": [loaded([at("stats/tab", "tab", "second"), at("stats/tab", "tab", "first")]), { tab: { key: "demo:second", path: "x" } }],
      "no tab": [pages, { error: "The extension Demo has no Stats tab for this link: it can't be opened." }],
      "not loaded": [loaded([at("stats/tab", "tab", "first")], "incompatible"), off],
      "not there": [pages.slice(0, 1), absent],
    },
    (extensions) => resolveStatsTabLink({ extension: "demo", path: "x" }, extensions),
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", "/");
});
it("following a link moves the address, tells again an address already there, and remembers where it was followed from", () => {
  const steps: unknown[] = [];
  let heard = 0;
  const listen = () => (heard += 1);
  window.addEventListener("hashchange", listen);
  const follow = (href: string, how: (href: string) => void = links.followDeepLink) => {
    heard = 0;
    how(href);
    steps.push([window.location.hash, heard, takeFollowedFrom(), takeFollowedFrom()]);
  };
  const leave = links.registerPageHost();
  follow("/#/runs/r1/nodes/design");
  follow("http://localhost:6280/#/pipelines/delivery");
  follow("#/pipelines/instance/delivery");
  follow("#/ext/demo/topbar/end/x");
  follow("#/ext/demo/topbar/end/x"); // the page may have been closed since
  follow("#/runs/r1/review"); // names nothing
  follow("#/settings");
  follow("#/runs/r2", followInPlace);
  leave();
  follow("#/runs/r3"); // a page without the app: it goes to the app's address
  window.removeEventListener("hashchange", listen);
  expect(steps).toEqual([
    // The browser tells of an address that changes, later: 1 is what the page tells itself.
    ["#/runs/r1/nodes/design", 0, "", null],
    ["#/pipelines/delivery", 0, "#/runs/r1/nodes/design", null],
    ["#/pipelines/instance/delivery", 0, "#/pipelines/delivery", null],
    ["#/ext/demo/topbar/end/x", 0, "#/pipelines/instance/delivery", null],
    ["#/ext/demo/topbar/end/x", 1, "#/ext/demo/topbar/end/x", null],
    ["#/ext/demo/topbar/end/x", 0, null, null],
    ["#/ext/demo/topbar/end/x", 0, null, null],
    ["#/runs/r2", 1, "#/ext/demo/topbar/end/x", null],
    ["#/runs/r3", 0, null, null],
  ]);
});
