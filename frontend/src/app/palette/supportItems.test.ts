import { describe, expect, it, vi } from "vitest";
import { buildSections } from "./paletteModel";
import { GROUP_ICONS } from "./paletteItems";
import { asideSupportAgent, liveSupportAgent as live, noSupportAgent as closed } from "../../test/fixtures/supportStatus";
import { supportItems } from "./supportItems";

const gestures = () => ({ showDialog: vi.fn(), ask: vi.fn(), expand: vi.fn() });

describe("the Support group of the palette", () => {
  it("without an agent: open one, or ask one about the text", () => {
    const g = gestures();
    const empty = supportItems("", closed, g);
    expect(empty.map((i) => i.label)).toEqual(["Open support agent…"]);
    empty[0].run();
    expect(g.showDialog).toHaveBeenCalledWith();
    const asking = supportItems("which Runs failed?", null, g);
    expect(asking.map((i) => i.label)).toEqual(["Ask the support agent: which Runs failed?"]);
    asking[0].run();
    expect(g.showDialog).toHaveBeenCalledWith("which Runs failed?");
  });

  it("with an agent open: show it or ask it at once, or open another", () => {
    const g = gestures();
    const empty = supportItems("", live, g);
    expect(empty.map((i) => i.label)).toEqual(["Open support agent", "Open another support agent…"]);
    expect(empty[0].lead).toEqual({ kind: "harness", harness: "claude" });
    expect(empty[0].hint).toBe("claude · opus · open");
    empty[0].run();
    expect(g.expand).toHaveBeenCalled();
    const asking = supportItems("how many Pipelines?", live, g);
    expect(asking.map((i) => i.label)).toEqual(["Ask the open agent: how many Pipelines?", "Ask another agent: how many Pipelines?"]);
    asking[0].run();
    expect(g.ask).toHaveBeenCalledWith("how many Pipelines?");
    expect(g.showDialog).not.toHaveBeenCalled();
    asking[1].run();
    expect(g.showDialog).toHaveBeenCalledWith("how many Pipelines?");
  });

  it("closes the list, after the results, and never under `>`", () => {
    expect(supportItems(null, live, gestures())).toEqual([]);
    const run = { id: "run:r1", group: "runs", label: "why the deploy failed", lead: { kind: "icon", icon: GROUP_ICONS.runs }, run: () => {} } as const;
    const sections = buildSections({
      items: [run],
      selection: [],
      recent: [],
      extensions: [],
      query: "deploy",
      expanded: new Set(),
      icons: GROUP_ICONS,
      support: { icon: GROUP_ICONS.commands, items: supportItems("deploy", closed, gestures()) },
    });
    expect(sections.map((s) => s.key)).toEqual(["runs", "support"]);
    expect(sections[1].title).toBe("Support");
  });

  it("says the open agent is set aside, or resuming", () => {
    const [show] = supportItems("", asideSupportAgent, gestures());
    expect(show.hint).toBe("claude · opus · set aside");
    const resuming = { ...asideSupportAgent, set_aside: { ...asideSupportAgent.set_aside!, resuming: true } };
    expect(supportItems("", resuming, gestures())[0].hint).toBe("claude · opus · resuming");
  });
});
