// CORE-698 — the Value field of a condition can be typed key by key. Always
// `userEvent.type`, never `fireEvent.change`: a whole-text change hides the bug.
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, it, expect, beforeEach } from "vitest";
import EdgeDetailPanel from "./EdgeDetailPanel";
import { useEditStore } from "../store/editStore";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EditorPipelineDef } from "../model/pipeline";
import { pickOption } from "../../test/kitSelect";

function makePipeline(when: unknown): EditorPipelineDef {
  return {
    name: "value-test",
    version: "1.0",
    variables: {},
    nodes: [
      {
        id: "judge",
        name: "judge",
        type: "agent",
        inputs: [{ name: "code" }],
        outputs: [
          {
            name: "review",
            frontmatter: {
              verdict: { type: "enum", allowed: ["PASS", "FAIL"] },
              score: { type: "int" },
              level: { type: "enum", allowed: ["1", "2", "3"] },
            },
          },
        ],
        interactive: false,
        view: { x: 0, y: 0 },
      },
      { id: "impl", name: "implementer", type: "agent", inputs: [{ name: "review" }], outputs: [{ name: "diff" }], interactive: false, view: { x: 200, y: 0 } },
    ],
    edges: [
      { source: { node: "judge", port: "review" }, target: { node: "impl", port: "review" }, when: when as EdgeDef["when"] },
    ],
  };
}

function open(when: unknown) {
  useEditStore.setState({
    openTabs: [
      { id: "tab1", scope: "repo", pipeline: makePipeline(when), prompts: {}, diagnostics: [], dirty: false, externalDirty: false },
    ],
    activeTabId: "tab1",
    selection: { kind: "edge", id: null, edgeIndex: 0 },
  });
  render(<EdgeDetailPanel />);
}

const when = () => useEditStore.getState().openTabs[0].pipeline.edges[0].when;
const field = (within_: HTMLElement = document.body) => within(within_).getByTestId<HTMLInputElement>("value-input");

/** Types `text` and checks after each key that the field holds what was typed so far. */
async function typeAndWatch(input: () => HTMLInputElement, text: string) {
  const user = userEvent.setup();
  await user.click(input());
  let typed = input().value;
  for (const key of text) {
    await user.keyboard(key);
    typed += key;
    expect(input()).toHaveValue(typed);
  }
}

beforeEach(() => {
  useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null } });
});

describe("EdgeDetailPanel — typing a condition's value (CORE-698)", () => {
  it("shows a list as typed after each key, on a new row", async () => {
    open(undefined);
    await userEvent.click(screen.getByTestId("add-condition"));
    pickOption(screen.getByTestId("field-dropdown"), "verdict");
    pickOption(screen.getByTestId("op-dropdown"), "in");
    expect(field()).toHaveValue("");
    await typeAndWatch(() => field(), "PASS, FAIL");
    expect(when()).toEqual({ verdict: { in: ["PASS", "FAIL"] } });
  });

  it.each(["in", "not_in"])("writes the numbers of a list as numbers under %s", async (op) => {
    open({ iter: { [op]: [] } });
    await typeAndWatch(() => field(), "3, 4");
    expect(when()).toEqual({ iter: { [op]: [3, 4] } });
  });

  it("keeps the numeric values of an enum as texts", async () => {
    open({ level: { in: [] } });
    await typeAndWatch(() => field(), "2, 3");
    expect(when()).toEqual({ level: { in: ["2", "3"] } });
  });

  it("takes a decimal under =", async () => {
    open({ score: { eq: "" } });
    await typeAndWatch(() => field(), "1.5");
    expect(when()).toEqual({ score: { eq: 1.5 } });
    await userEvent.clear(field());
    await typeAndWatch(() => field(), "-0.5");
    expect(when()).toEqual({ score: { eq: -0.5 } });
  });

  it("erases one character per Backspace, and tidies the list on blur", async () => {
    open({ verdict: { in: ["PASS", "FAIL"] } });
    const user = userEvent.setup();
    await user.click(field());
    for (const left of ["PASS, FAI", "PASS, FA", "PASS, F", "PASS, "]) {
      await user.keyboard("{Backspace}");
      expect(field()).toHaveValue(left);
    }
    expect(when()).toEqual({ verdict: { in: ["PASS"] } });
    await user.tab();
    expect(field()).toHaveValue("PASS");
  });

  it("shows the restored value when an undo lands while the field has the focus", async () => {
    open({ verdict: { in: ["PASS"] } });
    const before = useEditStore.getState().openTabs;
    await typeAndWatch(() => field(), ", FAIL");
    expect(when()).toEqual({ verdict: { in: ["PASS", "FAIL"] } });
    // The undo of a shared draft: the definition goes back, the edge stays selected.
    act(() => useEditStore.setState({ openTabs: before }));
    expect(field()).toHaveFocus();
    expect(field()).toHaveValue("PASS");
  });

  it("leaves a saved list of quoted numbers as it is until it is retyped", async () => {
    open({ iter: { in: ["3", "4"] } });
    expect(field()).toHaveValue('["3","4"]');
    await userEvent.click(screen.getByTestId("add-condition"));
    expect(when()).toMatchObject({ iter: { in: ["3", "4"] } });
    const row = () => screen.getAllByTestId("condition-row")[0];
    await userEvent.clear(field(row()));
    await typeAndWatch(() => field(row()), "3, 4");
    expect(when()).toMatchObject({ iter: { in: [3, 4] } });
  });

  it("takes a list in a member of « Any of » and leaves the others", async () => {
    open({ any: [{ verdict: { in: [] } }, { iter: { gte: 5 } }] });
    const member = () => screen.getAllByTestId("any-member")[0];
    await typeAndWatch(() => field(member()), "PASS, FAIL");
    expect(when()).toEqual({ any: [{ verdict: { in: ["PASS", "FAIL"] } }, { iter: { gte: 5 } }] });
  });
});
