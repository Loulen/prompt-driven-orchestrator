import { fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { dragCard, hit, holding, middle, nodeEl, pull, rim, view, within } from "../test/canvasPage";
import { cards, changed, named, openEditor, picked, startEditor, stopEditor, tab, wires } from "../test/editor";
import { end, flow, node, outputs, start, wire } from "../test/pipelineDoc";
import { at, click, look, pick, press, settle } from "../test/steps";
import { useWiringStore } from "../stores/wiringStore";

beforeEach(startEditor);
afterEach(stopEditor);
const put = (x: number, y: number) => ({ view: { x, y } });
const menu = () => look("canvas-context-menu");

const four = () => flow([start(put(60, 0)), node("a", put(0, 100)), node("b", { ...put(400, 100), outputs: outputs("x", "y") }), end(put(460, 400))], ["start.prompt>a.in"], { notes: [{ id: "n", content: "hi", ...put(700, 0) }] });

it("adds a node, a script, a note or a node of the library, clear of what is there", async () => {
  await openEditor({ p: four() }, { before: (d) => d.library.set("Reviewer", { name: "Reviewer", type: "agent", inputs: [], outputs: outputs("review"), interactive: true, model: "opus", prompt: "Read it.", isolated_worktree: true }) });
  await click("toolbar-add");
  const entries = look(document.querySelector("[role=menu]")!);
  await press("Escape");
  await settle(300);
  const seen: unknown[] = [entries];
  for (const entry of ["add-menu-node", "add-menu-node", "add-menu-script", "add-menu-note", "add-menu-note"]) {
    await pick("toolbar-add", entry);
    seen.push([entry, ...changed(), picked()]);
  }
  expect(seen).toEqual([
    [
      "[<bot> Node]",
      "[<square-terminal> Script node]",
      "[<sticky-note> Note]",
      "[<file-plus> Node from YAML…]",
      "---",
      "[<book-open> Library <chevron-right>]",
    ],
    ["add-menu-node", `+ new1 agent implementer @346,-60 in in out out {"free_live_artifacts":true,"isolated_worktree":false}`, "none"],
    ["add-menu-node", `+ new2 agent implementer-2 @98,284 in in out out {"free_live_artifacts":true,"isolated_worktree":false}`, "none"],
    ["add-menu-script", `+ new3 script script @346,524 out out {"free_live_artifacts":true,"isolated_worktree":false}`, "none"],
    ["add-menu-note", `+ note new4 @346,-180 ""`, "note new4"],
    ["add-menu-note", `+ note new5 @98,404 ""`, "note new5"],
  ]);
});

it("finds room beside a note nobody has placed yet", async () => {
  await openEditor({ p: flow([node("a", put(0, 0))], [], { notes: [{ id: "n", content: "Why", view: null }] }) });
  await pick("toolbar-add", "add-menu-note");
  expect(changed()).toEqual([`+ note new1 @364,-100 ""`]);
});

it("draws a loop whose cards nobody has placed yet, and takes one more beside it", async () => {
  const lost = (id: string) => ({ ...node(id), view: undefined });
  await openEditor({ p: flow([lost("a"), lost("b")], ["a.out>b.in", "b.out>a.in"], { loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3 }] as never }) });
  expect(document.querySelector(".cv-region")).not.toBeNull();
  await click("toolbar-add");
  await click("add-menu-node");
  expect(tab().pipeline.nodes).toHaveLength(3);
  // Room enough in the middle of the frame, and still not there: a card inside would read as one of its own.
  await stopEditor();
  startEditor();
  await openEditor({ p: flow([node("a", put(0, 0)), node("b", put(700, 500))], ["a.out>b.in", "b.out>a.in"], { loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3 }] as never }) });
  for (const entry of ["add-menu-node", "add-menu-note"]) await pick("toolbar-add", entry);
  expect([cards(/region-review/), changed().map((line) => line.replace(/( @\S+).*/, "$1"))]).toEqual([
    ["region-review @-20,-26 948x612 | "],
    ["+ new1 agent implementer @350,600", "+ note new2 @350,-120"],
  ]);
});

it("moves a card, several at once, or a note, one step of Undo each", async () => {
  const p = four();
  // This one is drawn 16 px lower than its place in the file, under a card with two outputs.
  p.notes!.push({ id: "low", content: "ho", ...put(700, 500) });
  await openEditor({ p });
  const seen: unknown[] = [];
  await dragCard("a", 40, 60);
  seen.push(["a card", ...changed(), picked()]);
  await dragCard("n", -30, 25);
  seen.push(["a note", ...changed(), picked()]);
  await hit(middle("a"));
  await holding("Control", () => hit(middle("b")));
  seen.push(["two picked", picked()]);
  await dragCard("b", 10, 200);
  seen.push(["both", ...changed()]);
  await hit({ x: 300, y: 700 });
  seen.push(["the canvas clicked", picked()]);
  await dragCard("a", 10, 0);
  seen.push(["one again", ...changed()]);
  await holding("Shift", () => pull([{ x: -40, y: 80 }, { x: 640, y: 640 }]));
  await dragCard("end", 0, 20);
  seen.push(["a box over all but the note", ...changed()]);
  await dragCard("low", 10, 20);
  seen.push(["the low note", ...changed()]);
  await hit({ x: 300, y: 700 });
  for (const key of ["z", "z", "z", "z", "z", "z"]) {
    await press(key, { ctrlKey: true });
    await settle(600);
    seen.push(["undo", ...changed()]);
  }
  // A pipeline without a loop loses a card, and what held to it.
  await hit(middle("a"), { button: 2 });
  await click("ctx-delete-node");
  await settle(300);
  seen.push(["deleted", ...changed()]);
  expect(seen).toEqual([
    ["a card", "- a agent A @0,100 out out", "+ a agent A @40,160 out out", "none"],
    ["a note", `- note n @700,0 "hi"`, `+ note n @670,25 "hi"`, "none"],
    ["two picked", "node b"],
    ["both", "- a agent A @40,160 out out", "- b agent B @400,100 out x+y", "+ a agent A @50,360 out out", "+ b agent B @410,300 out x+y"],
    ["the canvas clicked", "none"],
    ["one again", "- a agent A @50,360 out out", "+ a agent A @60,360 out out"],
    [
      "a box over all but the note",
      "- a agent A @60,360 out out",
      "- b agent B @410,300 out x+y",
      "- end end End @460,400 in result",
      "+ a agent A @60,380 out out",
      "+ b agent B @410,320 out x+y",
      "+ end end End @460,420 in result",
    ],
    ["the low note", `- note low @700,500 "ho"`, `+ note low @710,520 "ho"`],
    ["undo", `- note low @710,520 "ho"`, `+ note low @700,500 "ho"`],
    [
      "undo",
      "- a agent A @60,380 out out",
      "- b agent B @410,320 out x+y",
      "- end end End @460,420 in result",
      "+ a agent A @60,360 out out",
      "+ b agent B @410,300 out x+y",
      "+ end end End @460,400 in result",
    ],
    ["undo", "- a agent A @60,360 out out", "+ a agent A @50,360 out out"],
    ["undo", "- a agent A @50,360 out out", "- b agent B @410,300 out x+y", "+ a agent A @40,160 out out", "+ b agent B @400,100 out x+y"],
    ["undo", `- note n @670,25 "hi"`, `+ note n @700,0 "hi"`],
    ["undo", "- a agent A @40,160 out out", "+ a agent A @0,100 out out"],
    ["deleted", "- a agent A @0,100 out out", "- start.prompt>a.in"],
  ]);
});

it("draws a wire from any side of a card to any side of another, along the way the hand went", async () => {
  await openEditor({ p: four() });
  const seen: unknown[] = [];
  // Every wire is drawn on the same four cards.
  const draw = async (what: string, ...points: Parameters<typeof pull>[0]) => {
    await pull(points);
    const count = tab().pipeline.edges.length;
    const lines = changed();
    seen.push([what, ...lines, ...(lines.length ? wires(new RegExp(`^e-${count - 1}$`)) : []), picked()]);
    if (lines.length) await click("toolbar-undo");
    await settle(1000);
    changed();
  };
  await draw("right to left", rim("a", "right"), { x: 300, y: 132 }, rim("b", "left"));
  await draw("bottom to top, round the corner", rim("b", "bottom", 30), { x: 430, y: 300 }, rim("end", "top"));
  await draw("top to right", rim("b", "top"), { x: 504, y: 20 }, { x: 280, y: 20 }, { x: 280, y: 110 }, rim("a", "right", 10));
  await draw("left to bottom", rim("b", "left", 20), { x: 300, y: 260 }, { x: 104, y: 260 }, rim("a", "bottom"));
  await draw("into a card, near its left side", rim("a", "right"), within("b", 30, 40));
  await draw("onto itself", rim("a", "right"), { x: 260, y: 132 }, { x: 260, y: 40 }, { x: 104, y: 40 }, rim("a", "top"));
  await draw("from End", rim("end", "left"), middle("a"));
  await draw("into the right of End", rim("b", "bottom", 30), { x: 620, y: 412 }, rim("end", "right"));
  await draw("into the bottom of End", rim("b", "bottom", 30), { x: 380, y: 450 }, { x: 500, y: 450 }, rim("end", "bottom"));
  await draw("into the left of End", rim("b", "left", 20), { x: 380, y: 412 }, rim("end", "left"));
  await draw("onto a note", rim("b", "right"), middle("n"));
  await draw("into the void", rim("a", "right"), { x: 300, y: 500 });
  // A wire is pulled: a click on a border, then on another card, draws none.
  for (const place of [rim("a", "right"), rim("b", "left"), rim("a", "bottom"), middle("b")]) await hit(place);
  seen.push(["two clicks", ...changed(), picked()]);
  expect(seen).toEqual([
    [
      "right to left",
      `+ a.out>b.out {"mode":"manual","source_anchor":{"offset":32.5,"side":"right"},"target_anchor":{"offset":40.5,"side":"left"},"waypoints":[{"x":370,"y":133}]}`,
      "e-1 a>b 208,133 238,133 370,133 370,141 400,141",
      "none",
    ],
    [
      "bottom to top, round the corner",
      `+ b.x>end.result {"mode":"manual","source_anchor":{"offset":30,"side":"bottom"},"target_anchor":{"offset":40,"side":"top"},"target_side":"top","waypoints":[{"x":430,"y":315},{"x":460,"y":315},{"x":460,"y":370}]}`,
      "e-1 b>end 430,181 430,211 430,331 460,331 460,386 500,386 500,416 dashed",
      "  output @410,207 x",
      "none",
    ],
    [
      "top to right",
      `+ b.x>a.x {"mode":"manual","source_anchor":{"offset":104,"side":"top"},"target_anchor":{"offset":10,"side":"right"},"target_side":"right","waypoints":[{"x":504,"y":10},{"x":294,"y":10},{"x":294,"y":100},{"x":238,"y":100}]}`,
      "e-1 b>a 504,100 504,70 504,10 294,10 294,100 238,100 238,110 208,110",
      "  output @484,74 x",
      "none",
    ],
    [
      "left to bottom",
      `+ b.x>a.x {"mode":"manual","source_anchor":{"offset":20,"side":"left"},"target_anchor":{"offset":104,"side":"bottom"},"target_side":"bottom","waypoints":[{"x":370,"y":194},{"x":310,"y":194},{"x":310,"y":254},{"x":100,"y":254},{"x":100,"y":179}]}`,
      "e-1 b>a 400,120 370,120 370,210 310,210 310,270 100,270 100,195 104,195 104,165",
      "  output @391,100 x",
      "none",
    ],
    [
      "into a card, near its left side",
      `+ a.out>b.out {"mode":"manual","source_anchor":{"offset":32.5,"side":"right"},"target_anchor":{"offset":40,"side":"left"},"waypoints":[{"x":370,"y":133}]}`,
      "e-1 a>b 208,133 238,133 370,133 370,140 400,140",
      "none",
    ],
    [
      "onto itself",
      `+ a.out>a.out {"mode":"manual","source_anchor":{"offset":32.5,"side":"right"},"target_anchor":{"offset":104,"side":"top"},"target_side":"top","waypoints":[{"x":268,"y":133},{"x":268,"y":43},{"x":118,"y":43}]}`,
      `+ loop new1 bounded a {"max_iter":5}`,
      "e-1 a>a 208,133 238,133 268,133 268,43 104,43 104,70 104,100",
      "none",
    ],
    [
      "from End",
      "- end end End @460,400 in result",
      "+ end end End @119,133 in result",
      "e-0 start>a 140,12 170,12 180,12 180,90 -30,90 -30,133 0,133",
      "none",
    ],
    [
      "into the right of End",
      `+ b.x>end.result {"mode":"manual","source_anchor":{"offset":30,"side":"bottom"},"target_anchor":{"offset":12,"side":"right"},"target_side":"right","waypoints":[{"x":460,"y":195},{"x":460,"y":225},{"x":490,"y":225},{"x":490,"y":255},{"x":520,"y":255},{"x":520,"y":315},{"x":580,"y":315},{"x":580,"y":375},{"x":610,"y":375},{"x":610,"y":405},{"x":570,"y":405}]}`,
      "e-1 b>end 430,181 430,211 460,211 460,241 490,241 490,271 520,271 520,331 580,331 580,391 610,391 610,421 570,421 570,428 540,428 dashed",
      "  output @410,207 x",
      "none",
    ],
    [
      "into the bottom of End",
      `+ b.x>end.result {"mode":"manual","source_anchor":{"offset":30,"side":"bottom"},"target_anchor":{"offset":40,"side":"bottom"},"target_side":"bottom","waypoints":[{"x":430,"y":255},{"x":400,"y":255},{"x":400,"y":405},{"x":370,"y":405},{"x":370,"y":454}]}`,
      "e-1 b>end 430,181 430,211 430,271 400,271 400,421 370,421 370,470 500,470 500,440 dashed",
      "  output @410,207 x",
      "none",
    ],
    [
      "into the left of End",
      `+ b.x>end.result {"mode":"manual","source_anchor":{"offset":20,"side":"left"},"target_anchor":{"offset":12,"side":"left"},"waypoints":[{"x":370,"y":404},{"x":430,"y":404}]}`,
      "e-1 b>end 400,120 370,120 370,420 430,420 430,428 460,428 dashed",
      "  output @391,100 x",
      "none",
    ],
    ["onto a note", "none"],
    ["into the void", "none"],
    ["two clicks", "node b"],
  ]);
});

it("shows the way a wire takes while the hand draws it, on the grid the reader chose", async () => {
  await openEditor({ p: four() });
  const shown = () => {
    const drawn = document.querySelector("[data-testid=drag-connection-line]");
    const grid = document.querySelector<HTMLElement>("[data-testid=wiring-grid]")?.style;
    const { backgroundImage, backgroundSize, backgroundPosition } = grid ?? {};
    // It goes through the point the wire leaves from, under the cards, and takes no click.
    if (grid) expect([(208 - parseFloat(grid.left)) % parseFloat(grid.backgroundSize), (132.5 - parseFloat(grid.top)) % parseFloat(grid.backgroundSize), grid.zIndex, grid.pointerEvents]).toEqual([0, 0, "-1", "none"]);
    const marks = [...(drawn?.querySelectorAll("path, circle:not([opacity]), polygon") ?? [])].map((el) => el.getAttribute("d") ?? el.getAttribute("points") ?? `${el.getAttribute("cx")},${el.getAttribute("cy")} snapped ${el.getAttribute("data-snapped")}`);
    return [...marks, ...(drawn ? look(drawn)! : []), ...(backgroundImage ? [backgroundImage, backgroundSize, backgroundPosition] : []), ...cards().filter((c) => /^\S+ \S+ \S+ (rim|wire)/.test(c)).map((c) => c.split(" |")[0])].map((line) => named(line!));
  };
  const seen: unknown[] = [];
  const show = (what: string) => seen.push([what, ...shown()]);
  /** How wide the border takes a wire, on each side: as many pixels of the screen whatever the zoom. */
  const strips = () => ["top", "right", "bottom", "left"].map((side) => {
    const { width, height, cursor } = document.querySelector<HTMLElement>(`[data-id=b] [data-handleid=rim-${side}]`)!.style;
    return `${side} ${Math.round(parseFloat(side === "top" || side === "bottom" ? height : width) * view().zoom)}px ${cursor}`;
  });
  seen.push(strips());
  fireEvent.pointerEnter(at("canvas").querySelector("[data-id=b] [data-handleid=rim-left]")!);
  show("a rim under the pointer");
  fireEvent.pointerLeave(at("canvas").querySelector("[data-id=b] [data-handleid=rim-left]")!);
  show("no rim under it");
  let drop = await pull([rim("a", "right"), { x: 300, y: 137 }, { x: 337, y: 300 }], { hold: true });
  show("on the grid");
  await drop();
  show("let go in the void");
  drop = await pull([rim("a", "right"), { x: 300, y: 137 }, within("b", 30, 40)], { hold: true });
  show("over a card");
  await drop();
  useWiringStore.setState({ gridFeedback: "lines" });
  for (let i = 0; i < 6; i++) await click("toolbar-zoom-out");
  await settle(500);
  seen.push([view().zoom, ...strips()]);
  drop = await pull([rim("a", "right"), { x: 300, y: 137 }, { x: 337, y: 300 }], { hold: true });
  show("from far, on lines");
  fireEvent.keyDown(window, { key: "Shift" });
  await settle();
  show("free of the grid while Shift is down");
  await drop();
  useWiringStore.setState({ gridFeedback: "none" });
  drop = await pull([rim("a", "right"), { x: 300, y: 137 }], { hold: true });
  show("without a grid");
  await drop();
  expect([seen, changed()]).toEqual([
    [
      [
        "top 8px crosshair",
        "right 8px crosshair",
        "bottom 8px crosshair",
        "left 8px crosshair",
      ],
      ["a rim under the pointer", "b @400,100 208x81 rim"],
      ["no rim under it"],
      [
        "on the grid",
        "M 208,132.5 L 298,132.5 L 298,222.5 L 328,222.5 L 328,312.5",
        "328,312.5 snapped true",
        "snap ×1",
        "radial-gradient(circle, var(--color-st-await) 0.7px, transparent 0.8px)",
        "30px 30px",
        "-15px -15px",
      ],
      ["let go in the void"],
      [
        "over a card",
        "M 208,132.5 L 370,132.5 L 370,140 L 400,140",
        "400,140 392,135.5 392,144.5",
        "radial-gradient(circle, var(--color-st-await) 0.7px, transparent 0.8px)",
        "30px 30px",
        "-15px -15px",
        "b @400,100 208x81 wire",
      ],
      [
        0.401877572016461,
        "top 8px crosshair",
        "right 8px crosshair",
        "bottom 8px crosshair",
        "left 8px crosshair",
      ],
      [
        "from far, on lines",
        "M 208,132.5 L 328,132.5 L 328,312.5",
        "328,312.5 snapped true",
        "snap ×2 · 60px",
        "linear-gradient(to right, var(--color-st-await) 0 2.5px, transparent 2.5px),linear-gradient(to bottom, var(--color-st-await) 0 2.5px, transparent 2.5px)",
        "60px 60px, 60px 60px",
        "-0.1px 0px, 0px -0.3px",
      ],
      [
        "free of the grid while Shift is down",
        "M 208,132.5 L 328,132.5 L 328,300 L 337,300",
        "337,300 snapped false",
        "free",
        "linear-gradient(to right, var(--color-st-await) 0 2.5px, transparent 2.5px),linear-gradient(to bottom, var(--color-st-await) 0 2.5px, transparent 2.5px)",
        "60px 60px, 60px 60px",
        "-0.1px 0px, 0px -0.3px",
      ],
      ["without a grid", "M 208,132.5 L 328,132.5", "328,132.5 snapped true", "snap ×2 · 60px"],
    ],
    [
      `+ a.out>b.out {"mode":"manual","source_anchor":{"offset":32.5,"side":"right"},"target_anchor":{"offset":40,"side":"left"},"waypoints":[{"x":370,"y":133}]}`,
    ],
  ]);
});

const KEPT = {};
/** Two cards and their wire, alone. */
const pair = (over: Parameters<typeof wire>[1] = {}, text = "one.out>two.in", more: Parameters<typeof flow>[2] = {}) =>
  flow([node("one", put(0, 0)), node("two", { ...put(400, 300) })], [wire(text, over)], more);
const line = (i = 0) => document.querySelector(`[data-testid="orthogonal-edge-hit-e-${i}"]`)!;
const corridor = (i: number) => document.querySelectorAll("[data-testid^=edge-seg-handle-e-0-]")[i];
const spot = (el: Element) => {
  const [, x, y] = (el as HTMLElement).style.transform.match(/translate\((-?[\d.]+)px, (-?[\d.]+)px\)$/)!;
  return { x: Number(x), y: Number(y) };
};

it("reshapes a picked wire by its corridors, round the card it lands on", async () => {
  await openEditor({ p: pair() });
  const seen: unknown[] = [["at rest", ...wires()]];
  const thick = () => Number(document.querySelector<SVGElement>(".cv-edge__line")!.style.strokeWidth);
  const thin = thick();
  await hit({ x: 300, y: 100 }, { on: line() });
  expect(thick()).toBeGreaterThan(thin);
  seen.push(["picked", picked(), ...wires()]);
  // What the hand takes is above the cards, a picked one (1001) too.
  expect(Number((corridor(1) as HTMLElement).style.zIndex)).toBeGreaterThan(1001);
  const slide = async (what: string, i: number, dx: number, dy: number, init: object = {}) => {
    const { x, y } = spot(corridor(i));
    await pull([{ x, y }, { x: x + dx, y: y + dy }], { on: corridor(i), keys: init });
    seen.push([what, ...changed(), ...wires()]);
    if (init !== KEPT) await click("toolbar-undo");
    await settle(600);
    changed();
  };
  await slide("the corridor moved aside", 1, 47, 0);
  await slide("by its right button", 1, 40, 0, { button: 2 });
  await slide("past the card it lands on", 1, 500, 0);
  await slide("back before the card it leaves", 1, -400, 0);
  await slide("free of the grid", 1, 47, 0, { shiftKey: true });
  await slide("the last leg above the card", 2, 0, -120);
  await slide("the last leg across the card", 2, 0, 45);
  await slide("the first leg below its card", 0, 0, 100, KEPT);
  await slide("the corridor brought in line with it", 2, -62, 0, KEPT);
  await hit({ x: -200, y: 500 });
  seen.push(["the canvas clicked", picked(), ...wires()]);
  await click("toolbar-undo");
  await click("toolbar-undo");
  await settle(100);
  seen.push(["undone", ...changed(), ...wires()]);
  await hit({ x: 300, y: 100 }, { on: line() });
  const browsers = fireEvent.contextMenu(corridor(1));
  await settle(300);
  seen.push(["a right click on a corridor", menu(), browsers && "the browser's own menu", ...changed()]);
  expect(seen).toEqual([
    ["at rest", "e-0 one>two 208,33 238,33 300,33 300,333 370,333 400,333"],
    ["picked", "edge 0", "e-0 one>two 208,33 238,33 300,33 300,333 370,333 400,333 selected-edge 3 handles"],
    [
      "the corridor moved aside",
      "- one.out>two.in",
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":360,"y":33},{"x":360,"y":333}]}`,
      "e-0 one>two 208,33 238,33 360,33 360,333 370,333 400,333 selected-edge 3 handles",
    ],
    ["by its right button", "e-0 one>two 208,33 238,33 300,33 300,333 370,333 400,333 selected-edge 3 handles"],
    [
      "past the card it lands on",
      "- one.out>two.in",
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":810,"y":33},{"x":810,"y":410},{"x":370,"y":410}]}`,
      "e-0 one>two 208,33 238,33 810,33 810,410 370,410 370,333 400,333 selected-edge 4 handles",
    ],
    [
      "back before the card it leaves",
      "- one.out>two.in",
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":-90,"y":33},{"x":-90,"y":333}]}`,
      "e-0 one>two 208,33 238,33 -90,33 -90,333 370,333 400,333 selected-edge 3 handles",
    ],
    [
      "free of the grid",
      "- one.out>two.in",
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":347,"y":33},{"x":347,"y":333}]}`,
      "e-0 one>two 208,33 238,33 347,33 347,333 370,333 400,333 selected-edge 3 handles",
    ],
    [
      "the last leg above the card",
      "- one.out>two.in",
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":300,"y":33},{"x":300,"y":213},{"x":370,"y":213}]}`,
      "e-0 one>two 208,33 238,33 300,33 300,213 370,213 370,333 400,333 selected-edge 4 handles",
    ],
    [
      "the last leg across the card",
      "- one.out>two.in",
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":300,"y":33},{"x":300,"y":363},{"x":370,"y":363}]}`,
      "e-0 one>two 208,33 238,33 300,33 300,363 370,363 370,333 400,333 selected-edge 4 handles",
    ],
    [
      "the first leg below its card",
      "- one.out>two.in",
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":238,"y":123},{"x":300,"y":123},{"x":300,"y":333}]}`,
      "e-0 one>two 208,33 238,33 238,123 300,123 300,333 370,333 400,333 selected-edge 4 handles",
    ],
    [
      "the corridor brought in line with it",
      `- one.out>two.in {"mode":"manual","waypoints":[{"x":238,"y":123},{"x":300,"y":123},{"x":300,"y":333}]}`,
      `+ one.out>two.in {"mode":"manual","waypoints":[{"x":238,"y":333}]}`,
      "e-0 one>two 208,33 238,33 238,333 370,333 400,333 selected-edge 2 handles",
    ],
    ["the canvas clicked", "none", "e-0 one>two 208,33 238,33 238,333 370,333 400,333"],
    [
      "undone",
      `- one.out>two.in {"mode":"manual","waypoints":[{"x":238,"y":333}]}`,
      "+ one.out>two.in",
      "e-0 one>two 208,33 238,33 300,33 300,333 370,333 400,333",
    ],
    ["a right click on a corridor", null, false],
  ]);
});

it("holds a corridor out of the card it lands on, until the hand is past it", async () => {
  const over = { mode: "manual" as const, waypoints: [{ x: 100, y: 150 }, { x: -30, y: 150 }], source_anchor: { side: "bottom" as const, offset: 100 }, target_anchor: { side: "left" as const, offset: 33 } };
  await openEditor({ p: flow([node("one", put(0, 0)), node("two", put(20, 200))], [wire("one.out>two.in", over)]) });
  const seen: unknown[] = [["at rest", ...wires()]];
  await hit({ x: 100, y: 120 }, { on: line() });
  const flat = () => [...document.querySelectorAll("[data-testid^=edge-seg-handle-e-0-]")].find((el) => Math.abs(spot(el).y - 150) < 20)!;
  const held = spot(flat());
  const letGo = await pull([held, { x: held.x, y: held.y + 20 }], { on: flat(), hold: true });
  await settle(100);
  seen.push(["still in the hand", ...wires()]);
  await letGo();
  await click("toolbar-undo");
  await settle(600);
  changed();
  for (const [what, dy] of [["above it", 20], ["on it", 80], ["below it", 170]] as const) {
    const { x, y } = spot(flat());
    await pull([{ x, y }, { x, y: y + dy }], { on: flat() });
    seen.push([what, ...changed(), ...wires()]);
    if (tab().dirty) await click("toolbar-undo");
    await settle(600);
    changed();
  }
  expect(seen).toEqual([
    ["at rest", "e-0 one>two 100,65 100,95 100,150 -30,150 -30,233 -10,233 20,233"],
    ["still in the hand", "e-0 one>two 100,65 100,95 100,180 -30,180 -30,233 -10,233 20,233 selected-edge 4 handles"],
    [
      "above it",
      `- one.out>two.in {"mode":"manual","source_anchor":{"offset":100,"side":"bottom"},"target_anchor":{"offset":33,"side":"left"},"waypoints":[{"x":100,"y":150},{"x":-30,"y":150}]}`,
      `+ one.out>two.in {"mode":"manual","source_anchor":{"offset":100,"side":"bottom"},"target_anchor":{"offset":33,"side":"left"},"waypoints":[{"x":100,"y":180},{"x":-30,"y":180},{"x":-30,"y":233}]}`,
      "e-0 one>two 100,65 100,95 100,180 -30,180 -30,233 -10,233 20,233 selected-edge 4 handles",
    ],
    [
      "on it",
      `- one.out>two.in {"mode":"manual","source_anchor":{"offset":100,"side":"bottom"},"target_anchor":{"offset":33,"side":"left"},"waypoints":[{"x":100,"y":150},{"x":-30,"y":150}]}`,
      `+ one.out>two.in {"mode":"manual","source_anchor":{"offset":100,"side":"bottom"},"target_anchor":{"offset":33,"side":"left"},"waypoints":[{"x":100,"y":180},{"x":-30,"y":180},{"x":-30,"y":233}]}`,
      "e-0 one>two 100,65 100,95 100,180 -30,180 -30,233 -10,233 20,233 selected-edge 4 handles",
    ],
    [
      "below it",
      `- one.out>two.in {"mode":"manual","source_anchor":{"offset":100,"side":"bottom"},"target_anchor":{"offset":33,"side":"left"},"waypoints":[{"x":100,"y":150},{"x":-30,"y":150}]}`,
      `+ one.out>two.in {"mode":"manual","source_anchor":{"offset":100,"side":"bottom"},"target_anchor":{"offset":33,"side":"left"},"waypoints":[{"x":273,"y":95},{"x":273,"y":330},{"x":-30,"y":330},{"x":-30,"y":233}]}`,
      "e-0 one>two 100,65 100,95 273,95 273,330 -30,330 -30,233 -10,233 20,233 selected-edge 5 handles",
    ],
  ]);
});

it("moves a wire's labels where the hand drops them", async () => {
  await openEditor({ p: { ...pair({ when: { ok: { eq: true } }, show_output_labels: true }, "one.x+y>two.in"), nodes: [node("one", { ...put(0, 0), outputs: outputs("x", "y") }), node("two", put(400, 300))] } });
  const seen: unknown[] = [wires()];
  // The layer they are on lets the pointer through: a label the hand can take asks for it.
  const label = (kind: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid^="edge-${kind}"]:not(button)`)].find((el) => el.style.pointerEvents === "all")!;
  for (const [what, kind, keys] of [["an output", "output-label-e-0-y", {}], ["the condition", "condition-label-e-0", {}], ["by its right button", "condition-label-e-0", { button: 2 }]] as const) {
    const el = label(kind);
    const from = spot(el);
    // A hand that shakes moves nothing.
    await pull([from, { x: from.x + 1, y: from.y }], { on: el, keys });
    seen.push(changed());
    await pull([from, { x: from.x + 50, y: from.y - 30 }], { on: el, keys });
    seen.push([what, ...changed(), ...wires(), picked()]);
  }
  // Under the first card, drawn taller for its two outputs: the file keeps the place of a card of one.
  const x = label("output-label-e-0-x");
  await pull([spot(x), { x: spot(x).x + 50, y: spot(x).y + 200 }], { on: x });
  seen.push(["an output, lower", ...changed()]);
  await hit({ x: 600, y: 900 });
  await hit(spot(label("condition-label-e-0")), { on: label("condition-label-e-0") });
  seen.push(["clicked", picked(), ...changed()]);
  await hit({ x: 600, y: 900 });
  await hit(spot(label("output-label-e-0-x")), { on: label("output-label-e-0-x") });
  seen.push(["an output clicked", picked(), ...changed()]);
  await click("toolbar-undo");
  await click("toolbar-undo");
  await click("toolbar-undo");
  seen.push(["undone", ...changed()]);
  expect(seen).toEqual([
    ["e-0 one>two 208,33 238,33 300,33 300,349 370,349 400,349", "  output @217,13 x", "  output @217,53 y", "  condition @285,195 ok = true‹ok = true›"],
    [],
    [
      "an output",
      `- one.x+y>two.in {"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
      `+ one.x+y>two.in {"output_label_pos":{"y":{"x":267,"y":23}},"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
      "e-0 one>two 208,33 238,33 300,33 300,349 370,349 400,349 selected-edge 3 handles",
      "  output @217,13 x",
      "  output @267,23 y",
      "  condition @285,195 selected ok = true‹ok = true›",
      "edge 0",
    ],
    [],
    [
      "the condition",
      `- one.x+y>two.in {"output_label_pos":{"y":{"x":267,"y":23}},"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
      `+ one.x+y>two.in {"condition_label_pos":{"x":335,"y":149},"output_label_pos":{"y":{"x":267,"y":23}},"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
      "e-0 one>two 208,33 238,33 300,33 300,349 370,349 400,349 selected-edge 3 handles",
      "  output @217,13 x",
      "  output @267,23 y",
      "  condition @335,165 selected ok = true‹ok = true›",
      "edge 0",
    ],
    [],
    [
      "by its right button",
      "e-0 one>two 208,33 238,33 300,33 300,349 370,349 400,349 selected-edge 3 handles",
      "  output @217,13 x",
      "  output @267,23 y",
      "  condition @335,165 selected ok = true‹ok = true›",
      "edge 0",
    ],
    [
      "an output, lower",
      `- one.x+y>two.in {"condition_label_pos":{"x":335,"y":149},"output_label_pos":{"y":{"x":267,"y":23}},"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
      `+ one.x+y>two.in {"condition_label_pos":{"x":335,"y":149},"output_label_pos":{"x":{"x":267,"y":197},"y":{"x":267,"y":23}},"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
    ],
    ["clicked", "edge 0"],
    ["an output clicked", "edge 0"],
    [
      "undone",
      `- one.x+y>two.in {"condition_label_pos":{"x":335,"y":149},"output_label_pos":{"x":{"x":267,"y":197},"y":{"x":267,"y":23}},"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
      `+ one.x+y>two.in {"show_output_labels":true,"when":{"ok":{"eq":true}}}`,
    ],
  ]);
});

const loop = () => flow(
  [start(put(60, 0)), node("src", { ...put(0, 100), outputs: [{ name: "items", frontmatter: { files: { type: "list" }, tags: { type: "list" }, ok: { type: "bool" } } }] as never }), node("a", put(400, 100)), node("b", put(400, 300)), node("c", put(800, 100)), node("d", put(800, 300)), end(put(460, 500))],
  ["src.items>a.in", "a.out>b.in", "a.out>c.in", "c.out>d.in", "d.out>c.in", "b.out>end.result"],
  { loops: [{ id: "l", kind: "bounded", members: ["c", "d"], max_iter: 3 }], notes: [{ id: "n", content: "hi", ...put(800, 500) }] },
);

it("picks a loop by its corner, the card picked before let go", async () => {
  await openEditor({ p: flow([node("a", put(0, 0)), node("b", put(0, 200)), node("c", put(500, 0))], [], { loops: [{ id: "l", kind: "bounded", members: ["a", "b"], max_iter: 3 }] as never }) });
  const outlined = () => [...document.querySelectorAll<HTMLElement>(".react-flow__node.selected")].map((el) => el.dataset.id);
  await hit(middle("c"), { on: nodeEl("c") });
  const card = [picked(), outlined()];
  await click("loop-region-header");
  await settle(100);
  expect([card, [picked(), outlined()]]).toEqual([["node c", ["c"]], ["region l", []]]);
});

it("offers on a right click what each thing of the canvas can do", async () => {
  await openEditor({ p: loop() });
  const seen: unknown[] = [];
  const open = (id: string) => hit(middle(id), { button: 2 });
  for (const id of ["start", "src", "a", "c", "n", "end"]) {
    await open(id);
    seen.push([id, menu(), picked()]);
    await press("Escape");
    await settle(300);
    seen.push(["closed", menu()]);
  }
  await hit({ x: 300, y: 130 }, { on: line(0), button: 2 });
  seen.push(["a wire", menu(), picked()]);
  await press("a");
  await press("a", {}, document.body);
  seen.push(["another key", menu()]);
  await press("Escape", {}, document.body);
  await settle(300);
  seen.push(["Escape, the keyboard being elsewhere", menu()]);
  await hit({ x: 300, y: 130 }, { on: line(0), button: 2 });
  await click("context-menu-backdrop");
  await settle(300);
  seen.push(["a click away", menu()]);
  await open("a");
  fireEvent.contextMenu(at("context-menu-backdrop"));
  await settle(300);
  seen.push(["a right click away", menu(), ...changed()]);
  await holding("Shift", () => pull([{ x: 380, y: 80 }, { x: 640, y: 420 }]));
  await hit(middle("b"), { on: nodeEl("b").querySelector(".cv-n")!, button: 2 });
  seen.push(["two cards picked", menu()]);
  await click("ctx-fanout-files");
  await settle(300);
  seen.push(["fanned out", ...changed(), ...cards(/region/), picked()]);
  expect(seen).toEqual([
    ["start", null, "none"],
    ["closed", null],
    ["src", ["[<copy>Duplicate]", "[<file-down>Export as YAML…]", "[<trash2>Delete]"], "none"],
    ["closed", null],
    [
      "a",
      ["[<copy>Duplicate]", `[<split>Fan out over "files"]`, `[<split>Fan out over "tags"]`, "[<file-down>Export as YAML…]", "[<trash2>Delete]"],
      "none",
    ],
    ["closed", null],
    ["c", ["[<copy>Duplicate]", "[<file-down>Export as YAML…]", "[<trash2>Delete]"], "none"],
    ["closed", null],
    ["n", ["[<trash2>Delete note]"], "none"],
    ["closed", null],
    ["end", null, "none"],
    ["closed", null],
    ["a wire", ["[<trash2>Delete edge]"], "none"],
    ["another key", ["[<trash2>Delete edge]"]],
    ["Escape, the keyboard being elsewhere", null],
    ["a click away", null],
    ["a right click away", null],
    [
      "two cards picked",
      ["[<copy>Duplicate]", `[<split>Fan out over "files"]`, `[<split>Fan out over "tags"]`, "[<file-down>Export as YAML…]", "[<trash2>Delete]"],
    ],
    [
      "fanned out",
      `+ loop new1 collection a,b {"over":"files"}`,
      "region-l @780,74 248x312 | ",
      "region-chrome-l @780,74 248x312 | [<repeat> max 3]‹Loop region l · max 3›",
      "region-new1 @380,74 248x312 | ",
      "region-chrome-new1 @380,74 248x312 | [<split> over files]‹Collection region new1 · over files›",
      "none",
    ],
  ]);
});

it("duplicates and deletes from that menu, with what held to it", async () => {
  await openEditor({ p: loop() });
  const seen: unknown[] = [];
  const take = async (what: string, open: () => Promise<void>, entry: string) => {
    await open();
    await click(entry.startsWith("ctx") || entry.startsWith("context") ? entry : [...document.querySelectorAll("[role=menuitem]")].find((el) => el.textContent === entry)!);
    await settle(300);
    seen.push([what, ...changed(), picked(), menu()]);
  };
  await take("a card duplicated", () => hit(middle("a"), { button: 2 }), "Duplicate");
  await take("a wire", () => hit({ x: 300, y: 130 }, { on: line(1), button: 2 }), "Delete edge");
  await take("the last wire of a loop", () => hit({ x: 900, y: 200 }, { on: line(2), button: 2 }), "ctx-delete-edge");
  seen.push(look(screen.getByRole("dialog")));
  await click(screen.getByText("Cancel"));
  await settle(300);
  seen.push(["kept", ...changed(), screen.queryByRole("dialog")]);
  await take("again", () => hit({ x: 900, y: 200 }, { on: line(2), button: 2 }), "ctx-delete-edge");
  await click(screen.getByRole("button", { name: /Delete/ }));
  await settle(300);
  seen.push(["confirmed", ...changed(), screen.queryByRole("dialog")]);
  await click("toolbar-undo");
  changed();
  await take("a card of a loop", () => hit(middle("c"), { button: 2 }), "ctx-delete-node");
  await take("a note", () => hit(middle("n"), { button: 2 }), "context-menu-delete");
  expect(seen).toEqual([
    ["a card duplicated", "+ new1 agent A copy @440,140 out out", "none", null],
    ["a wire", "- a.out>b.in", "none", null],
    ["the last wire of a loop", "none", null],
    [
      "Destroy this loop?‹Destroy this loop?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Its bound and iteration state go",
      "l",
      "[Cancel] [Delete edge & destroy loop]",
    ],
    ["kept", null],
    ["again", "none", null],
    ["confirmed", "- c.out>d.in", `- loop l bounded c,d {"max_iter":3}`, null],
    [
      "a card of a loop",
      "- c agent C @800,100 out out",
      "- a.out>c.in",
      "- c.out>d.in",
      "- d.out>c.in",
      `- loop l bounded c,d {"max_iter":3}`,
      "none",
      null,
    ],
    ["a note", `- note n @800,500 "hi"`, "none", null],
  ]);
});

it("names every loop that goes with a wire", async () => {
  const one = loop();
  await openEditor({ p: { ...one, loops: [...one.loops!, { id: "m", kind: "bounded", members: ["a", "c", "d"], max_iter: 2 }] } });
  await hit({ x: 900, y: 200 }, { on: line(3), button: 2 });
  await click("ctx-delete-edge");
  await settle(300);
  const asked = look(screen.getByRole("dialog"));
  await click("destroy-loop-confirm");
  await settle(300);
  expect([asked, changed()]).toEqual([
    [
      "Destroy these loops?‹Destroy these loops?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Their bounds and iteration state go",
      "l m",
      "[Cancel] [Delete edge & destroy loops]",
    ],
    ["- c.out>d.in", `- loop l bounded c,d {"max_iter":3}`, `- loop m bounded a,c,d {"max_iter":2}`],
  ]);
});
