/** The rules of the catalogue of extensions, as tables: conditions, attributes, what may be hidden, the Project of a Run. */
import { expect, it } from "vitest";
import { at, anExtension } from "../../test/extension";
import { table } from "../../test/table";
import { ELEMENT_DEFAULTS } from "../../lib/appearance";
import type { When } from "../generated/When";
import { isAttributeFilterActive, matchesAttributes } from "./attributes";
import { projectOfRun } from "./context";
import { declaredDefaults, hideableContributions } from "./hideableContributions";
import { extensionIconUrl } from "./sectionLayout";
import type { LoadedExtension } from "./store";
import { evaluateWhen, lookup } from "./when";

it("a `when` is read on what the place knows: an absent key is nothing, an unknown operator never holds", () => {
  const context = { location: "topbar/end", run: { status: "running", attributes: { "test/by": "alice" }, name: "", stalled: false }, project: null, count: 0 };
  table<unknown, boolean>(
    {
      "nothing asked": [undefined, true],
      "there is a Run": [{ has: "run" }, true],
      "no Project": [{ has: "project" }, false],
      "an empty name": [{ has: "run.name" }, false],
      "a `false`": [{ has: "run.stalled" }, false],
      "a zero is something": [{ has: "count" }, true],
      "deeper than there is": [{ has: "run.status.deeper" }, false],
      "a text has no length": [{ has: "run.status.length" }, false],
      "the same": [{ eq: ["run.status", "running"] }, true],
      "another": [{ eq: ["run.status", "done"] }, false],
      "a number": [{ eq: ["count", "0"] }, true],
      "an absent key is not « undefined »": [{ eq: ["project.id", "undefined"] }, false],
      "nor « null »": [{ eq: ["project", "null"] }, false],
      not: [{ not: { has: "project" } }, true],
      all: [{ all: [{ has: "run" }, { eq: ["location", "topbar/end"] }] }, true],
      "all but one": [{ all: [{ has: "run" }, { has: "project" }] }, false],
      "all of nothing": [{ all: [] }, true],
      any: [{ any: [{ has: "project" }, { eq: ["run.attributes.test/by", "alice"] }] }, true],
      "any of nothing": [{ any: [] }, false],
      "an operator of a later version": [{ matches: ["run.status", "r.*"] }, false],
    },
    (when) => evaluateWhen(when as When, context),
  );
  expect([lookup(context, "run.attributes.test/by"), lookup(context, "project.name"), lookup(null, "x")]).toEqual(["alice", undefined, undefined]);
});

it("a list keeps what carries every attribute asked for", () => {
  const carried = { "test/by": "alice", "other/team": "red" };
  table<[Record<string, string> | undefined, Record<string, string>], [boolean, boolean]>(
    {
      "nothing asked": [[undefined, {}], [true, false]],
      one: [[carried, { "test/by": "alice" }], [true, true]],
      "both": [[carried, { "test/by": "alice", "other/team": "red" }], [true, true]],
      "one of the two": [[carried, { "test/by": "alice", "other/team": "blue" }], [false, true]],
      "without attributes": [[undefined, { "test/by": "alice" }], [false, true]],
    },
    ([has, asked]) => [matchesAttributes(has, asked), isAttributeFilterActive(asked)],
  );
});

it("an extension's elements can be hidden in the lists and on the canvas, and some are until asked for", () => {
  const loaded = (id: string, contributions: object[], status: LoadedExtension["status"] = "ready"): LoadedExtension => ({
    entry: anExtension(id, contributions as never),
    status,
    module: { shown: () => null, quiet: () => null, act: () => null },
  });
  const quiet = (location: string, id: string, type = "decoration") => at(location, type, id, { component: "quiet", hidden_by_default: true });
  const extensions = [
    loaded("alpha", [
      at("run/item", "decoration", "shown", { label: "Tasks" }), quiet("run/item", "size"), quiet("run/item/people", "people"), at("run/item", "decoration", "gone"), at("run/item", "action", "act"),
      quiet("marker/item", "marker"), quiet("trigger/item", "trigger"), quiet("pipeline/item", "pipeline"), quiet("run/info", "info", "section"), quiet("statusbar", "status"),
    ]),
    loaded("beta", [at("run/item/people", "decoration", "shown")]),
    loaded("gamma", [quiet("run/item", "late")], "loading"),
  ];
  expect(hideableContributions(extensions, "runs.list", ["run/item", "run/item/people"])).toEqual([
    { id: "runs.list.ext.alpha:shown", label: "Alpha · Tasks", location: "run/item", hiddenByDefault: false },
    { id: "runs.list.ext.alpha:size", label: "Alpha · size", location: "run/item", hiddenByDefault: true },
    { id: "runs.list.ext.alpha:people", label: "Alpha · people", location: "run/item/people", hiddenByDefault: true },
    { id: "runs.list.ext.beta:shown", label: "Beta · shown", location: "run/item/people", hiddenByDefault: false },
  ]);
  expect(declaredDefaults(extensions)).toEqual({
    ...ELEMENT_DEFAULTS,
    "runs.list.ext.alpha:size": false,
    "runs.list.ext.alpha:people": false,
    "run.canvas.ext.alpha:marker": false,
    "triggers.list.ext.alpha:trigger": false,
    "pipelines.list.ext.alpha:pipeline": false,
    "run.info.ext.alpha:info": false,
  });
  expect(declaredDefaults([loaded("alpha", [at("run/item", "decoration", "shown")])])).toEqual(ELEMENT_DEFAULTS);
});

it("the Project of a Run is the one its root was launched in, never its repository's; an archived Run, not listed, has its own (ADR-0087)", () => {
  const run = (run_id: string, project_id: string | null, parent_run_id: string | null = null) => ({ run_id, project_id, parent_run_id, effective_repo: "/repos/pdo" });
  const runs = [run("r1", "p1"), run("free", null), run("child", null, "r1"), run("moved", "p2", "r1"), run("lost", "gone")];
  const projects = [{ id: "p1", name: "PDO", members: ["/repos/pdo"], attributes: { "test/team": "core" } }, { id: "p2", name: "Shop", members: [] }];
  const of = (id: string, own?: string) => projectOfRun(id, runs as never, projects as never, own);
  const pdo = { id: "p1", name: "PDO", attributes: { "test/team": "core" } };
  table<[string, string?], object | null>(
    {
      launched: [["r1"], pdo],
      "in no Project, though it works in its repository": [["free", "p1"], null],
      "a Run another one started": [["child"], pdo],
      "even in another Project": [["moved"], pdo],
      "in a Project that is gone": [["lost"], null],
      "not listed": [["archived"], null],
      "not listed, with its own": [["archived", "p2"], { id: "p2", name: "Shop", attributes: {} }],
    },
    ([id, own]) => of(id, own),
  );
});

it("an extension shows the icon it declares, else its first page's that has one, else none", () => {
  const section = at("run/new", "section", "s");
  const page = (id: string, icon?: string) => at("topbar/end", "page", id, { icon });
  table<object, string | null>(
    {
      declared: [anExtension("demo", [section, page("p", "/page.svg")], { icon: "/logo.svg" }), "/logo.svg"],
      "of its page": [anExtension("demo", [section, page("bare"), page("p", "/page.svg")]), "/page.svg"],
      "of a panel, which does not count": [anExtension("demo", [at("topbar/end", "panel", "p", { icon: "/panel.svg" })]), null],
      none: [{ id: "bare", name: "Bare", version: "0.1.0" }, null],
    },
    (extension) => extensionIconUrl(extension as never),
  );
});
