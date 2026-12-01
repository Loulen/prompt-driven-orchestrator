import { describe, expect, it } from "vitest";
import type { ExtensionEntry } from "../generated/ExtensionEntry";
import type { UiContribution } from "../generated/UiContribution";
import { ELEMENT_DEFAULTS } from "../../lib/appearance";
import { declaredDefaults, hideableContributions } from "./hideableContributions";
import type { LoadedExtension } from "./store";

function loaded(id: string, name: string, contributions: Partial<UiContribution>[], status: LoadedExtension["status"] = "ready"): LoadedExtension {
  const entry = {
    id,
    name,
    version: "1.0.0",
    ui: { bundle_url: "", react_major: 19, ui_module_major: null, contributions, commands: [], locations: [] },
  } as unknown as ExtensionEntry;
  return { entry, status, module: { Badge: () => null, People: () => null } } as unknown as LoadedExtension;
}

const decoration = (location: string, id: string, label: string, component = "Badge") =>
  ({ location, id, label, type: "decoration", component }) as Partial<UiContribution>;

describe("the hideable contributions of a surface", () => {
  it("lists each decoration of its locations as « Extension · label », in the catalogue's order", () => {
    const extensions = [
      loaded("alpha", "Alpha", [decoration("run/item", "tasks", "Tasks"), decoration("trigger/item", "x", "Elsewhere")]),
      loaded("beta", "Beta", [decoration("run/item/people", "people", "People", "People")]),
    ];
    expect(hideableContributions(extensions, "runs.list", ["run/item", "run/item/people"])).toEqual([
      { id: "runs.list.ext.alpha:tasks", label: "Alpha · Tasks", location: "run/item", hiddenByDefault: false },
      { id: "runs.list.ext.beta:people", label: "Beta · People", location: "run/item/people", hiddenByDefault: false },
    ]);
  });

  it("leaves out a contribution whose bundle is not ready or exports nothing to draw", () => {
    const extensions = [
      loaded("alpha", "Alpha", [decoration("run/item", "tasks", "Tasks")], "loading"),
      loaded("beta", "Beta", [decoration("run/item", "none", "None", "Missing")]),
    ];
    expect(hideableContributions(extensions, "runs.list", ["run/item"])).toEqual([]);
  });

  it("says which contribution its extension declares hidden by default", () => {
    const extensions = [
      loaded("alpha", "Alpha", [
        decoration("run/item", "shown", "Shown"),
        { ...decoration("run/item", "quiet", "Quiet"), hidden_by_default: true },
      ]),
    ];
    expect(hideableContributions(extensions, "runs.list", ["run/item"]).map((c) => [c.id, c.hiddenByDefault])).toEqual([
      ["runs.list.ext.alpha:shown", false],
      ["runs.list.ext.alpha:quiet", true],
    ]);
  });
});

describe("the effective defaults of the Apparence", () => {
  it("are the core's, plus « hidden » for each loaded contribution of a masquable location that declares it", () => {
    const extensions = [
      loaded("alpha", "Alpha", [
        decoration("run/item", "shown", "Shown"),
        { ...decoration("run/item", "quiet", "Quiet"), hidden_by_default: true },
        { ...decoration("marker/item", "marker", "Marker"), hidden_by_default: true },
        { ...decoration("trigger/item", "trigger", "Trigger"), hidden_by_default: true },
        { ...decoration("pipeline/item", "pipeline", "Pipeline"), hidden_by_default: true },
        { ...decoration("run/item/people", "people", "People", "People"), hidden_by_default: true },
        { location: "run/info", id: "info", label: "Info", type: "section", component: "Badge", hidden_by_default: true },
      ]),
    ];
    expect(declaredDefaults(extensions)).toEqual({
      ...ELEMENT_DEFAULTS,
      "runs.list.ext.alpha:quiet": false,
      "runs.list.ext.alpha:people": false,
      "run.canvas.ext.alpha:marker": false,
      "triggers.list.ext.alpha:trigger": false,
      "pipelines.list.ext.alpha:pipeline": false,
      "run.info.ext.alpha:info": false,
    });
  });

  it("ignore the declaration outside a masquable location, and an extension that is not loaded", () => {
    const extensions = [
      loaded("alpha", "Alpha", [{ ...decoration("statusbar", "status", "Status"), hidden_by_default: true }]),
      loaded("beta", "Beta", [{ ...decoration("run/item", "quiet", "Quiet"), hidden_by_default: true }], "loading"),
    ];
    expect(declaredDefaults(extensions)).toEqual(ELEMENT_DEFAULTS);
  });
});
