import { describe, expect, it } from "vitest";
import { anchorPoint } from "../lib/anchorSide";
import { boxesOverlap, type Box } from "../lib/compactLayout";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { PortSide } from "../shared/generated/PortSide";
import { changes, docLines, end, flow, node, outputs, start, wire } from "../test/pipelineDoc";
import { compactCanvas, estimateNoteHeight, markerPillWidth, type CardSize } from "./model/compactCanvas";
import { editCardHeight, grownCanvas } from "./model/grownCanvas";
import { markerGrownCanvas, markerHeight } from "./model/markerCanvas";
import type { EditorPipelineDef } from "./model/pipeline";

/**
 * Where a canvas draws a pipeline whose cards are not the height their places were chosen
 * for: taller with several outputs or a decorated marker, shorter on a Run. Exact places on a
 * small pipeline, then what must hold on a large one whatever the size of the cards.
 */
const at = (x: number, y: number) => ({ view: { x, y } });
const frozen = <T>(value: T): T => {
  if (value && typeof value === "object") Object.values(Object.freeze(value)).forEach(frozen);
  return value;
};
const note = (id: string, content: string, x: number, y: number) => ({ id, content, view: { x, y } });

/** Start over a, b beside a; a loops back from b; End below; labels, waypoints and a note. */
const small = (over: Partial<EditorPipelineDef> = {}) =>
  frozen(
    flow(
      [start(at(74, 0)), node("a", at(0, 60)), node("b", { ...at(300, 60), outputs: outputs("out", "spec", "notes") }), node("c", at(300, 200)), end(at(376, 320))],
      [
        wire("start.prompt>a.prompt", { source_anchor: { side: "bottom", offset: 20 }, target_side: "top" }),
        wire("a.out>b.in", { condition_label_pos: { x: 250, y: 93 }, output_label_pos: { out: { x: 220, y: 93 } } } as never),
        wire("b.out>c.in", { source_anchor: { side: "bottom", offset: 104 }, target_side: "top" }),
        wire("c.out>b.in", { target_side: "right", mode: "manual", waypoints: [{ x: 560, y: 233 }, { x: 560, y: 93 }], condition_label_pos: { x: 540, y: 160 } }),
        wire("c.out>end.result", { source_anchor: { side: "bottom" }, target_anchor: { side: "top" } }),
      ],
      { notes: [note("n1", "Beside c", 0, 200)] as never, ...over },
    ),
  );
const line = ({ x, y, w, h }: Box) => `${x},${y} ${w}x${h}`;
const boxes = (cards: Record<string, Box>) => Object.fromEntries(Object.entries(cards).map(([id, box]) => [id, line(box)]));

describe("the edit canvas, its cards as high as their outputs", () => {
  it("is drawn as stored while each card has one output", () => {
    const stored = small({ nodes: small().nodes.map((n) => ({ ...n, outputs: n.outputs.slice(0, 1) })) });
    const grown = grownCanvas(stored);
    expect([grown.pipeline === stored, grown.cards, grown.toStored(500), editCardHeight(1), editCardHeight(3)]).toEqual([true, {}, 500, 65, 97]);
  });

  it("goes down under the highest card of a row, a side port staying where it was", () => {
    const stored = small();
    const { pipeline, cards } = grownCanvas(stored);
    expect([changes(stored, pipeline), boxes(cards)]).toEqual([
      [
        "- c agent C @300,200 out out",
        "- end end End @376,320 in result",
        `- a.out>b.in {"condition_label_pos":{"x":250,"y":93},"output_label_pos":{"out":{"x":220,"y":93}}}`,
        `- c.out>b.in {"condition_label_pos":{"x":540,"y":160},"mode":"manual","target_side":"right","waypoints":[{"x":560,"y":233},{"x":560,"y":93}]}`,
        `- note n1 @0,200 "Beside c"`,
        "+ c agent C @300,232 out out",
        "+ end end End @376,352 in result",
        `+ a.out>b.in {"condition_label_pos":{"x":250,"y":93},"output_label_pos":{"out":{"x":220,"y":93}},"target_anchor":{"offset":32.5,"side":"left"}}`,
        `+ c.out>b.in {"condition_label_pos":{"x":540,"y":192},"mode":"manual","target_anchor":{"offset":32.5,"side":"right"},"target_side":"right","waypoints":[{"x":560,"y":265},{"x":560,"y":93}]}`,
        `+ note n1 @0,232 "Beside c"`,
      ],
      { a: "0,60 208x65", b: "300,60 208x97", c: "300,232 208x65" },
    ]);
  });

  it("gives a place back as stored, against the layout without what is being moved", () => {
    const { toStored } = grownCanvas(small({ nodes: small().nodes.map((n) => (n.id === "a" ? { ...n, outputs: outputs("x", "y") } : n)) }));
    expect([60, 100, 232, 500].map((y) => [toStored(y), toStored(y, new Set()), toStored(y, new Set(["b"])), toStored(y, new Set(["a", "b"])), toStored(y, new Set(["n1"]))])).toEqual([[60, 60, 60, 60, 60], [100, 100, 100, 100, 100], [200, 200, 216, 232, 200], [468, 468, 484, 500, 468]]);
  });

  it("places what has no place yet", () => {
    const bare = node("b", { view: undefined, outputs: outputs("x", "y") });
    const stored = flow([bare, { ...bare, id: "c" }], ["b.x>c.in"], { notes: [{ id: "n1", content: "hi" }] as never });
    expect(docLines(grownCanvas(stored).pipeline)).toEqual([
      `name: "flow"`,
      `version: "1.0"`,
      "variables: {}",
      "b agent B @200,80 out x+y",
      "c agent B @200,236 out x+y",
      `b.x>c.in {"source_anchor":{"offset":32.5,"side":"right"},"target_anchor":{"offset":32.5,"side":"left"}}`,
      `note n1 @240,80 "hi"`,
    ]);
  });
});

describe("a Run's canvas whose markers carry a row", () => {
  it("goes down under a decorated marker, centred where its pill was", () => {
    const stored = small();
    expect(markerGrownCanvas(stored, new Set())).toBe(stored);
    expect([markerHeight(false), markerHeight(true)]).toEqual([24, 47]);
    expect(Object.fromEntries(["start", "end"].map((id) => [id, changes(stored, markerGrownCanvas(stored, new Set([id])))]))).toEqual({ start: [
      "- start start Start @74,0 out prompt",
      "- a agent A @0,60 out out",
      "- b agent B @300,60 out out+spec+notes",
      "- c agent C @300,200 out out",
      "- end end End @376,320 in result",
      `- start.prompt>a.prompt {"source_anchor":{"offset":20,"side":"bottom"},"target_side":"top"}`,
      `- a.out>b.in {"condition_label_pos":{"x":250,"y":93},"output_label_pos":{"out":{"x":220,"y":93}}}`,
      `- c.out>b.in {"condition_label_pos":{"x":540,"y":160},"mode":"manual","target_side":"right","waypoints":[{"x":560,"y":233},{"x":560,"y":93}]}`,
      `- note n1 @0,200 "Beside c"`,
      "+ start start Start @4.5,0 out prompt",
      "+ a agent A @0,83 out out",
      "+ b agent B @300,83 out out+spec+notes",
      "+ c agent C @300,223 out out",
      "+ end end End @376,343 in result",
      `+ start.prompt>a.prompt {"source_anchor":{"offset":89.5,"side":"bottom"},"target_side":"top"}`,
      `+ a.out>b.in {"condition_label_pos":{"x":250,"y":116},"output_label_pos":{"out":{"x":220,"y":116}}}`,
      `+ c.out>b.in {"condition_label_pos":{"x":540,"y":183},"mode":"manual","target_side":"right","waypoints":[{"x":560,"y":256},{"x":560,"y":116}]}`,
      `+ note n1 @0,223 "Beside c"`,
    ], end: ["- end end End @376,320 in result", "+ end end End @299.5,320 in result"] });
  });

  it("leaves a marker that is already as wide as a card, and one placed by nobody at its usual place", () => {
    const wide = flow([start({ name: "a marker name far longer than any card" })], []);
    expect(markerGrownCanvas(wide, new Set(["start"])).nodes[0].view).toEqual({ x: 0, y: 0 });
    expect(docLines(markerGrownCanvas(flow([start({ view: undefined }), node("a", at(0, 100))], [], { notes: [{ id: "n1", content: "hi" }] as never }), new Set(["start"])))).toEqual([`name: "flow"`, `version: "1.0"`, "variables: {}", "start start Start @130.5,80 out prompt", "a agent A @0,100 out out", `note n1 @240,80 "hi"`]);
  });

  it("measures a pill by its name, a card's width at most", () => {
    expect([markerPillWidth("Start", () => 26), markerPillWidth("Kick-off the nightly batch", () => 400), markerPillWidth("start", () => null), markerPillWidth("x".repeat(40), () => null)]).toEqual([60, 208, 69, 208]);
  });
});

const SIZES: [string, CardSize][] = [["one row of cells", { width: 208, height: 49 }], ["its header only", { width: 208, height: 26 }], ["one line", { width: 168, height: 30 }]];

describe("a Run's canvas whose cards are shorter", () => {
  it("rises as much as the cards above lost, a side port folding onto the first part of its card", () => {
    // An orchestrator with child runs, alone beside c, keeps their line whatever the size.
    const stored = small({ nodes: [...small().nodes, node("d", at(600, 60))] });
    const drawn = SIZES.map(([size, card]) => {
      const { pipeline, cards } = compactCanvas(stored, { card, withRuns: new Set(["d"]) });
      return [size, changes(stored, pipeline), boxes(cards)];
    });
    expect(drawn).toEqual([
      [
        "one row of cells",
        [
          "- c agent C @300,200 out out",
          "- end end End @376,320 in result",
          `- a.out>b.in {"condition_label_pos":{"x":250,"y":93},"output_label_pos":{"out":{"x":220,"y":93}}}`,
          `- c.out>b.in {"condition_label_pos":{"x":540,"y":160},"mode":"manual","target_side":"right","waypoints":[{"x":560,"y":233},{"x":560,"y":93}]}`,
          `- note n1 @0,200 "Beside c"`,
          "+ c agent C @300,184 out out",
          "+ end end End @376,288 in result",
          `+ a.out>b.in {"condition_label_pos":{"x":250,"y":84},"output_label_pos":{"out":{"x":220,"y":84}},"source_anchor":{"offset":24,"side":"right"},"target_anchor":{"offset":24,"side":"left"}}`,
          `+ c.out>b.in {"condition_label_pos":{"x":540,"y":144},"mode":"manual","source_anchor":{"offset":24,"side":"right"},"target_anchor":{"offset":24,"side":"right"},"target_side":"right","waypoints":[{"x":560,"y":208},{"x":560,"y":84}]}`,
          `+ note n1 @0,184 "Beside c"`,
        ],
        { a: "0,60 208x49", b: "300,60 208x49", c: "300,184 208x49", d: "600,60 208x71" },
      ],
      [
        "its header only",
        [
          "- c agent C @300,200 out out",
          "- end end End @376,320 in result",
          `- a.out>b.in {"condition_label_pos":{"x":250,"y":93},"output_label_pos":{"out":{"x":220,"y":93}}}`,
          `- c.out>b.in {"condition_label_pos":{"x":540,"y":160},"mode":"manual","target_side":"right","waypoints":[{"x":560,"y":233},{"x":560,"y":93}]}`,
          `- note n1 @0,200 "Beside c"`,
          "+ c agent C @300,161 out out",
          "+ end end End @376,242 in result",
          `+ a.out>b.in {"condition_label_pos":{"x":250,"y":73},"output_label_pos":{"out":{"x":220,"y":73}},"source_anchor":{"offset":13,"side":"right"},"target_anchor":{"offset":13,"side":"left"}}`,
          `+ c.out>b.in {"condition_label_pos":{"x":540,"y":121},"mode":"manual","source_anchor":{"offset":13,"side":"right"},"target_anchor":{"offset":13,"side":"right"},"target_side":"right","waypoints":[{"x":560,"y":174},{"x":560,"y":73}]}`,
          `+ note n1 @0,154 "Beside c"`,
        ],
        { a: "0,60 208x26", b: "300,60 208x26", c: "300,161 208x26", d: "600,60 208x48" },
      ],
      [
        "one line",
        [
          "- c agent C @300,200 out out",
          "- end end End @376,320 in result",
          `- a.out>b.in {"condition_label_pos":{"x":250,"y":93},"output_label_pos":{"out":{"x":220,"y":93}}}`,
          `- b.out>c.in {"source_anchor":{"offset":104,"side":"bottom"},"target_side":"top"}`,
          `- c.out>b.in {"condition_label_pos":{"x":540,"y":160},"mode":"manual","target_side":"right","waypoints":[{"x":560,"y":233},{"x":560,"y":93}]}`,
          `- note n1 @0,200 "Beside c"`,
          "+ c agent C @300,165 out out",
          "+ end end End @376,250 in result",
          `+ a.out>b.in {"condition_label_pos":{"x":250,"y":75},"output_label_pos":{"out":{"x":220,"y":75}},"source_anchor":{"offset":15,"side":"right"},"target_anchor":{"offset":15,"side":"left"}}`,
          `+ b.out>c.in {"source_anchor":{"offset":84,"side":"bottom"},"target_side":"top"}`,
          `+ c.out>b.in {"condition_label_pos":{"x":540,"y":125},"mode":"manual","source_anchor":{"offset":15,"side":"right"},"target_anchor":{"offset":15,"side":"right"},"target_side":"right","waypoints":[{"x":560,"y":180},{"x":560,"y":75}]}`,
          `+ note n1 @0,162 "Beside c"`,
        ],
        { a: "20,60 168x30", b: "320,60 168x30", c: "320,165 168x30", d: "620,60 168x52" },
      ],
    ]);
    // One line by default.
    expect(compactCanvas(stored, { withRuns: new Set(["d"]) })).toEqual(compactCanvas(stored, { card: SIZES[2][1], withRuns: new Set(["d"]) }));
    // A hand-drawn way into the left of a card follows its folded port.
    const bent = flow([node("a"), node("b", at(0, 100)), node("c", at(300, 300))], [wire("b.out>c.in", { mode: "manual", waypoints: [{ x: 250, y: 133 }, { x: 250, y: 333 }] })]);
    expect(compactCanvas(bent).pipeline.edges[0].waypoints).toEqual([{ x: 250, y: 80 }, { x: 250, y: 245 }]);
    // A label pinned between two rows rises with what is around it.
    const below = flow([node("a"), node("b", at(0, 200))], [wire("a.out>b.in", { source_anchor: { side: "bottom" }, target_side: "top", output_label_pos: { out: { x: 104, y: 150 } } })]);
    expect(changes(below, compactCanvas(below).pipeline)).toEqual([
      "- b agent B @0,200 out out",
      `- a.out>b.in {"output_label_pos":{"out":{"x":104,"y":150}},"source_anchor":{"side":"bottom"},"target_side":"top"}`,
      "+ b agent B @0,165 out out",
      `+ a.out>b.in {"output_label_pos":{"out":{"x":104,"y":115}},"source_anchor":{"side":"bottom"},"target_side":"top"}`,
    ]);
  });

  it("places what has no place yet, there too", () => {
    const { pipeline } = compactCanvas(flow([node("a"), node("b", { view: undefined }), node("c", { view: undefined })]));
    expect(pipeline.nodes.map((n) => [n.id, n.view!.x, n.view!.y])).toEqual([["a", 0, 0], ["b", 200, 185], ["c", 200, 290]]);
  });

  it("changes nothing where there is nothing to shorten", () => {
    const stored = flow([start(), end(at(0, 100))], [wire("start.prompt>end.result", { mode: "manual", waypoints: [{ x: 30, y: 50 }] })]);
    expect(changes(stored, compactCanvas(stored).pipeline)).toEqual([]);
  });

  it("lands on the left of a node that declares its input, whatever the file says", () => {
    const stored = flow([node("a"), node("sw", { ...at(400, 0), type: "switch" as never })], [wire("a.out>sw.in", { target_side: "right" })]);
    expect(changes(stored, compactCanvas(stored).pipeline)).toEqual([
      `- a.out>sw.in {"target_side":"right"}`,
      `+ a.out>sw.in {"source_anchor":{"offset":15,"side":"right"},"target_anchor":{"offset":15,"side":"left"},"target_side":"right"}`,
    ]);
  });

  it("holds a high note that would rise onto a card, and lets the others follow", () => {
    const stored = flow([node("a"), node("b", at(300, 100)), node("c", at(300, 200)), node("d", at(0, 500))], [], { notes: [note("high", "a line\n".repeat(17), 0, 80), note("low", "hi", 600, 300)] as never });
    expect(changes(stored, compactCanvas(stored).pipeline)).toEqual([
      "- b agent B @300,100 out out",
      "- c agent C @300,200 out out",
      "- d agent D @0,500 out out",
      "- note high @0,80 \"a line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\n\"",
      `- note low @600,300 "hi"`,
      "+ b agent B @300,65 out out",
      "+ c agent C @300,165 out out",
      "+ d agent D @0,465 out out",
      "+ note high @0,45 \"a line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\na line\\n\"",
      `+ note low @600,265 "hi"`,
    ]);
    expect([estimateNoteHeight("a".repeat(20)), estimateNoteHeight("界".repeat(20)), estimateNoteHeight("one\n\nthree")]).toEqual([33, 50, 67]);
  });
});

/** Four columns of six cards under a fork, a loop, a merge, conditions between the rows, a note beside one. */
function large(): EditorPipelineDef {
  const spot = (col: number, row: number) => ({ x: 40 + col * 296, y: 100 + row * 140 });
  const place = (id: string, col: number, row: number) => node(id, { view: spot(col, row) });
  const cols = [0, 1, 2, 3];
  const rows = [1, 2, 3, 4, 5, 6];
  const fork = cols.map((col) => {
    const x = spot(1, 0).x + 60 + col * 30;
    return wire(`fetch.out>n${col}1.in`, {
      source_anchor: { side: "bottom", offset: 60 + col * 30 }, target_side: "top", mode: "manual",
      waypoints: [{ x, y: 200 }, { x: spot(col, 1).x + 104, y: 200 }], output_label_pos: { out: { x, y: 180 } },
    });
  });
  const down = cols.flatMap((col) => rows.slice(0, 5).map((row) => wire(`n${col}${row}.out>n${col}${row + 1}.in`, { source_anchor: { side: "bottom" }, target_side: "top" })));
  const right = spot(0, 0).x + 240;
  return flow(
    [
      start({ view: { x: spot(1, 0).x + 80, y: 20 } }), place("fetch", 1, 0), ...cols.flatMap((col) => rows.map((row) => place(`n${col}${row}`, col, row))),
      place("approve", 1, 7), place("post", 0, 8), place("publish", 1, 8), place("rollback", 2, 8), place("archive", 3, 8), end({ view: { x: spot(1, 9).x + 80, y: spot(1, 9).y } }),
    ],
    [
      wire("start.prompt>fetch.prompt", { target_side: "top" }), ...fork, ...down,
      wire("n04.out>n03.in", { target_side: "right", mode: "manual", waypoints: [{ x: right, y: spot(0, 4).y + 33 }, { x: right, y: spot(0, 3).y + 33 }], condition_label_pos: { x: right, y: spot(0, 3).y + 100 } }),
      wire("n06.out>approve.in", { target_side: "left", mode: "manual", waypoints: [{ x: right, y: spot(0, 6).y + 33 }, { x: right, y: spot(1, 7).y + 33 }] }),
      wire("approve.out>publish.in", { source_anchor: { side: "bottom" }, target_side: "top", condition_label_pos: { x: spot(1, 7).x + 104, y: spot(1, 7).y + 102 } }),
      wire("approve.out>rollback.in", { source_anchor: { side: "right" }, target_side: "top" }),
      wire("publish.out>end.result", { source_anchor: { side: "bottom" }, target_side: "top" }),
    ],
    { notes: [note("n1", "Stores pull the new catalogue at 06:00.", spot(2, 7).x, spot(2, 7).y)] as never },
  );
}

describe.each([...SIZES, ["one line, both markers decorated", SIZES[2][1]] as [string, CardSize]])("a large canvas, its cards at %s", (what, card) => {
  const withRuns = new Set(["n32", "n04", "n22"]);
  const decorated = new Set(what.includes("decorated") ? ["start", "end"] : []);
  const stored = markerGrownCanvas(large(), decorated);
  const drawn = compactCanvas(frozen(stored), { withRuns, card, decorated });
  const box = (p: EditorPipelineDef, id: string, high: (id: string) => Box | undefined): Box => {
    const n = p.nodes.find((m) => m.id === id)!;
    const marker = n.type === "start" || n.type === "end";
    return high(id) ?? { x: n.view!.x, y: n.view!.y, w: marker ? (decorated.has(id) ? 208 : 60) : 208, h: marker ? markerHeight(decorated.has(id)) : 65 + (withRuns.has(id) ? 22 : 0) };
  };
  const before = (id: string) => box(stored, id, () => undefined);
  const after = (id: string) => box(drawn.pipeline, id, (i) => drawn.cards[i]);

  it("covers nothing: no card, marker, note or label on another", () => {
    const all: [string, Box][] = [...drawn.pipeline.nodes.map((n): [string, Box] => [n.id, after(n.id)]), ...drawn.pipeline.notes!.map((n): [string, Box] => [n.id, { x: n.view!.x, y: n.view!.y, w: 200, h: estimateNoteHeight(n.content) }])];
    const covered = all.flatMap(([a, one], i) => all.slice(i + 1).filter(([, two]) => boxesOverlap(one, two)).map(([b]) => `${a} and ${b}`));
    const labels = drawn.pipeline.edges.flatMap((e) => [...(e.condition_label_pos ? [e.condition_label_pos] : []), ...Object.values(e.output_label_pos ?? {})]);
    const hidden = labels.filter((p) => Object.values(drawn.cards).some((c) => p.x > c.x && p.x < c.x + c.w && p.y > c.y && p.y < c.y + c.h));
    expect([covered, hidden, labels.length]).toEqual([[], [], 6]);
  });

  it("bends no edge more: each segment keeps its direction, from the port to the port", () => {
    const round = (p: { x: number; y: number }) => ({ x: Math.round(p.x), y: Math.round(p.y) });
    const directions = (e: EdgeDef, where: (id: string) => Box) => {
      const port = (id: string, anchor: EdgeDef["source_anchor"], side: PortSide) => {
        const { x, y, w, h } = where(id);
        return round(anchorPoint({ x, y, width: w, height: h }, anchor, side));
      };
      const points = [port(e.source.node, e.source_anchor, e.source_anchor?.side ?? "right"), ...(e.waypoints ?? []), port(e.target.node, e.target_anchor, e.target_anchor?.side ?? e.target_side ?? "left")];
      return points.slice(1).map((p, i) => (p.y === points[i].y ? "across" : p.x === points[i].x ? "down" : "aslant")).join(" ");
    };
    const manual = stored.edges.map((e, i) => [e, drawn.pipeline.edges[i]]).filter(([e]) => e.mode === "manual");
    expect(manual).toHaveLength(6);
    for (const [was, is] of manual) expect(directions(is, after), `${was.source.node} to ${was.target.node}`).toBe(directions(was, before));
  });

  it("rises row by row, the cards of a row level", () => {
    const rows = [1, 2, 3, 4, 5, 6].map((row) => [0, 1, 2, 3].map((col) => after(`n${col}${row}`).y));
    expect(rows.every((row) => new Set(row).size === 1)).toBe(true);
    const gain = 65 - card.height;
    const shift = before("n01").y - after("n01").y;
    expect(rows.map(([y], i) => before(`n0${i + 1}`).y - y - shift)).toEqual([0, 1, 2, 3, 4, 5].map((above) => above * gain));
  });
});
