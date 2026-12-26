import { afterEach, expect, it, vi } from "vitest";
import type { EditorNodeDef, EditorPipelineDef } from "../pipeline/model/pipeline";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { NodeType } from "../shared/generated/NodeType";
import { box, line, poly } from "../test/polyline";
import { table } from "../test/table";
import { shouldAutoSnapToLiveNode } from "./autoSnap";
import { canvasNodeIdOf, registerCanvasReveal, revealCanvasNodes } from "./canvasReveal";
import { revealViewport, unionRect } from "./canvasRevealViewport";
import { boxesOverlap, compactBands, compactLayout, compactShift, type CompactRect } from "./compactLayout";
import { growBands, growShift, growUnshift } from "./growLayout";
import {
  collectionFanoutFields, collectionFanoutNudges, generatedRegionId, materializeMissingRegions, reconcileLoopRegions, regionsDestroyedByEdgeRemoval,
} from "./loopRegions";
import {
  carriesIsolation, defaultIsolation, isNodeIsolated, nodeIsolation, resolveIsolation, WORKSPACE_CHOICES, workspaceButton, workspaceLabel,
  worktreePathFor,
} from "./nodeIsolation";
import { CARD_HEIGHT, CARD_WIDTH, fallbackNodeSpot, fallbackNoteSpot, freeDropSpot, type Point } from "./nodePlacement";

const node = (id: string, extra: Partial<EditorNodeDef> = {}): EditorNodeDef => ({
  id, name: id, type: "agent", inputs: [], outputs: [{ name: "out" }], interactive: false, ...extra,
});
/** A graph from its arrows, « a>b b>a », with the loops drawn on it. */
const graph = (nodes: string, arrows: string, loops?: LoopRegion[]): EditorPipelineDef => ({
  name: "p", variables: {}, nodes: nodes.split(" ").filter(Boolean).map((id) => node(id, id === "legacy" ? { type: "loop" } : {})),
  edges: arrows.split(" ").filter(Boolean).map((arrow) => {
    const [from, to] = arrow.split(">");
    return { source: { node: from, port: "out" }, target: { node: to, port: "in" } };
  }),
  ...(loops ? { loops } : {}),
});
const bounded = (...members: string[]): LoopRegion => ({ id: "review", kind: "bounded", members, max_iter: 3 });
const each = (...members: string[]): LoopRegion => ({ id: "per-issue", kind: "collection", over: "issues", members });

it("a drawn cycle gets its loop, a loop dies with its last cycle, and a deleted node leaves no ghost in one", () => {
  // The daemon derives the same ids: these two are pinned on its side too.
  expect(generatedRegionId(["impl", "rev"])).toBe("loop-2e1c629fbe6d531a");
  expect(generatedRegionId(["rev", "impl"])).toBe("loop-2e1c629fbe6d531a");
  expect(generatedRegionId(["aaaa1111"])).toBe("loop-4f5ab6d49af12362");

  const born = ({ nodes, edges, loops }: EditorPipelineDef) =>
    materializeMissingRegions(nodes, edges, loops).map(({ id, ...region }) => {
      expect(id).toBe(generatedRegionId(region.members));
      return region;
    });
  const loop = (...members: string[]) => ({ kind: "bounded" as const, members, max_iter: 5 });
  table<EditorPipelineDef, Omit<LoopRegion, "id">[]>(
    {
      "no cycle": [graph("a b c", "a>b b>c a>c"), []],
      "two nodes, in the pipeline's order": [graph("start rev impl", "start>impl impl>rev rev>impl"), [loop("rev", "impl")]],
      "on itself": [graph("a b", "b>b a>b"), [loop("b")]],
      "two apart, and a third inside a longer one": [graph("a b c d e", "d>e e>d a>b b>c c>a b>a"), [loop("a", "b", "c"), loop("d", "e")]],
      "covered, whatever the order": [graph("a b", "a>b b>a", [bounded("b", "a")]), []],
      "a loop on part of it does not cover it": [graph("a b c", "a>b b>c c>a", [bounded("a", "b")]), [loop("a", "b", "c")]],
      "back by its second way out": [graph("a b c", "a>c a>b b>a"), [loop("a", "b")]],
      "a loop that leads into another one": [graph("a b c", "a>b b>a c>a c>c"), [loop("a", "b"), loop("c")]],
      "one that leads to a later node's: in the pipeline's order": [graph("a b c", "a>c c>c a>b b>a"), [loop("a", "b"), loop("c")]],
      "a loop of as many others does not either": [graph("a b c", "a>b b>a", [bounded("a", "c")]), [loop("a", "b")]],
      "through a node of the old loop type": [graph("a legacy", "a>legacy legacy>a"), []],
      "towards a node that is gone": [graph("a", "a>ghost ghost>a"), []],
    },
    born,
  );

  const twoWays = graph("impl rev mid", "impl>rev rev>impl rev>mid mid>impl", [bounded("impl", "rev", "mid"), each("mid")]);
  table<[EditorPipelineDef, number], string[]>(
    {
      "its only way back": [[graph("s impl rev", "s>impl impl>rev rev>impl", [bounded("impl", "rev")]), 2], ["review"]],
      "its way in": [[graph("s impl rev", "s>impl impl>rev rev>impl", [bounded("impl", "rev")]), 0], []],
      "one way back of two": [[twoWays, 1], []],
      "the edge both ways share": [[twoWays, 0], ["review"]],
      "a loop over a list has no cycle to lose": [[graph("a b", "a>b b>a", [each("a", "b")]), 0], []],
      "a loop already without a cycle": [[graph("a b", "a>b", [bounded("a", "b")]), 0], []],
      "no such edge": [[twoWays, 4], []],
      "no loop at all": [[graph("a b", "a>b b>a"), 0], []],
    },
    ([pipeline, index]) => regionsDestroyedByEdgeRemoval(pipeline, index),
  );
  expect(regionsDestroyedByEdgeRemoval(twoWays, -1)).toEqual([]);

  table(
    {
      "nothing gone": [graph("a b", "a>b b>a", [bounded("a", "b")]), [bounded("a", "b")]],
      "its cycle went with the node": [graph("s impl", "s>impl", [bounded("impl", "rev")]), []],
      "the others still turn": [graph("a b", "a>b b>a", [bounded("a", "b", "c")]), [bounded("a", "b")]],
      "one left, on itself": [graph("a", "a>a", [bounded("a", "b")]), [bounded("a")]],
      "nobody left": [graph("a", "", [bounded("x", "y"), each("x")]), []],
      "over a list: the ones left": [graph("a", "", [each("a", "gone")]), [each("a")]],
      "no loops": [graph("a", ""), []],
    },
    reconcileLoopRegions,
  );
});

it("a list that reaches a node offers one lap per item, once per node, and none where it already runs so", () => {
  const list = (name: string) => ({ name, frontmatter: { [name]: { type: "list" }, title: { type: "string" } } });
  const triage = node("triage", { name: "Triage", outputs: [list("issues"), { name: "out", frontmatter: { title: { type: "string" } } }, list("files")] });
  const wires = (...edges: [string, string, string][]): EdgeDef[] =>
    edges.map(([source, ports, target]) => ({ source: ports.includes("+") ? { node: source, ports: ports.split("+") } : { node: source, port: ports }, target: { node: target, port: "in" } }));
  const p = (edges: EdgeDef[], loops?: LoopRegion[]): EditorPipelineDef => ({ ...graph("fixer tester", ""), nodes: [triage, node("fixer"), node("tester", { name: "Tester" })], edges, loops });
  const nudge = (id: string, name: string) => ({
    id: `fanout:${id}`,
    message: `"Triage" emits a list into "${name}". Select the member(s) and choose "fan out over a collection" to run one lap per item.`,
  });
  const both = wires(["triage", "issues", "fixer"], ["triage", "files", "fixer"], ["triage", "out+issues", "tester"], ["fixer", "out", "tester"], ["ghost", "issues", "fixer"]);
  table<EditorPipelineDef, [string[], object[]]>(
    {
      "two nodes, three lists": [p(both), [["issues", "files"], [nudge("fixer", "fixer"), nudge("tester", "Tester")]]],
      "one already runs per item": [p(both, [each("fixer"), bounded("tester")]), [["issues", "files"], [nudge("tester", "Tester")]]],
      "no list": [p(wires(["triage", "out", "fixer"])), [[], []]],
      "towards a node that is gone": [p(wires(["triage", "issues", "gone"])), [[], [nudge("gone", "gone")]]],
    },
    (pipeline) => [collectionFanoutFields(pipeline, ["fixer", "tester"]), collectionFanoutNudges(pipeline)],
  );
  // A list that stays among the chosen nodes is no reason to run them per item.
  expect(collectionFanoutFields(p(both), ["triage", "fixer", "tester"])).toEqual([]);
  expect(collectionFanoutFields(p(both), ["tester"])).toEqual(["issues"]);
});

it("where a node works: shared unless it says otherwise, and no choice for what never runs", () => {
  table(
    {
      agent: ["agent", [false, true, false]], script: ["script", [false, true, false]], start: ["start", [null, null, null]], end: ["end", [null, null, null]],
      switch: ["switch", [null, null, null]], loop: ["loop", [null, null, null]], "a type nobody knows": ["merge", [null, null, null]],
    },
    (type) => {
      const answers = [undefined, true, false].map((stated) => resolveIsolation(type, stated));
      expect(resolveIsolation(type, null)).toBe(answers[0]);
      if (type !== "merge") {
        const of = (isolated_worktree?: boolean) => node("n", { type: type as NodeType, isolated_worktree });
        expect([undefined, true, false].map((stated) => nodeIsolation(of(stated)))).toEqual(answers);
        expect([undefined, true, false].map((stated) => isNodeIsolated(of(stated)))).toEqual(answers.map((a) => a === true));
        expect([defaultIsolation(type as NodeType), carriesIsolation(type as NodeType)]).toEqual([answers[0], answers[0] !== null]);
      }
      return answers;
    },
  );
  expect(WORKSPACE_CHOICES.map((c) => c.isolated)).toEqual([true, false]);
  expect([true, false].map((isolated) => [workspaceLabel(isolated), workspaceButton(isolated), worktreePathFor("spec", isolated)])).toEqual([
    ["Isolated worktree", "Isolated", ".pdo/runs/<run>/nodes/spec/iter-<n>"],
    ["Run worktree", "Shared", ".pdo/runs/<run>/worktree"],
  ]);
});

it("a new card lands where it was asked, or beside: to the right first, on screen, off the cards and the loops", () => {
  const [start, end] = [0, 1].map(fallbackNodeSpot);
  expect(line([start, end, fallbackNoteSpot(0), fallbackNoteSpot(1)])).toBe("200,80 200,220 240,80 240,200");
  // Several in a row: each sees the ones before it.
  const add = (base: string, count: number, there: Point[], visible?: string, loops: string[] = []) => {
    const placed = [...there];
    for (let i = 0; i < count; i++) placed.push(freeDropSpot(poly(base)[0], placed, visible ? box(visible) : null, loops.map(box)));
    const all = placed.map(({ x, y }) => ({ x, y, w: CARD_WIDTH, h: CARD_HEIGHT }));
    if (there.length < 9) expect(all.flatMap((a, i) => all.slice(i + 1).filter((b) => boxesOverlap(a, b)))).toEqual([]);
    return line(placed.slice(there.length));
  };
  const full = Array.from({ length: 400 }, (_, i) => ({ x: (i % 20) * 100, y: Math.floor(i / 20) * 80 }));
  table(
    {
      "nothing in the way": [add("400,300", 1, poly("4000,4000")), "400,300"],
      "six in a row: four across, then a new line": [add("400,300", 6, []), "400,300 648,300 896,300 1144,300 400,420 648,420"],
      "on a new pipeline, beside its End": [add("400,300", 2, [start, end]), "648,300 896,300"],
      "on End itself": [add("200,220", 1, [start, end]), "448,220"],
      "on screen, right then left": [add("200,150", 2, [start, end], "-190,-310 959x1000"), "448,150 -48,150"],
      "a wide screen moves nothing": [add("400,300", 2, [], "0,0 2000x1200"), "400,300 648,300"],
      "the right of the screen is its edge: the line below, then above, then left": [add("480,300", 4, [], "0,0 700x1200"), "480,300 480,420 480,180 232,300"],
      "only the strip along the edge is left": [add("126,110", 1, [start, end, ...poly("126,350 126,-130")], "-77,-230 614x761"), "-77,110"],
      "only the strip along the bottom is left": [add("0,0", 1, poly("0,60"), "0,0 208x290"), "0,210"],
      "only the strip along the top": [add("0,210", 1, poly("0,150"), "0,0 208x290"), "0,0"],
      "a screen smaller than a card": [add("400,300", 2, [], "0,0 20x20"), "400,300 648,300"],
      "a canvas not measured yet": [add("400,300", 2, [], "0,0 0x0"), "400,300 648,300"],
      "a loop under it": [add("400,300", 1, [], undefined, ["380,270 500x140"]), "896,300"],
      "loops that stop just beside it, on each side": [add("400,300", 1, [], undefined, ["100,300 300x65", "608,300 300x65", "400,100 208x200", "400,380 208x200"]), "400,300"],
      "a loop under it, on screen": [add("400,300", 1, [], "0,0 1000x1200", ["380,270 500x140"]), "400,420"],
      "cards everywhere: somewhere all the same": [add("400,300", 1, full), "400,900"],
    },
    (spots) => spots,
  );
});

const heights = (text: string) =>
  text.split(" ").map((t, i) => {
    const [y, h, drawn] = t.split(/[:>]/).map(Number);
    return { id: `${i}`, x: i * 260, y, w: 208, h, hCompact: drawn, hGrown: drawn };
  });

it("cards that grow push down what lies under their row, and only that", () => {
  const shifts = (rects: string, at: number[]) => at.map((y) => growShift(growBands(heights(rects)), y));
  table<[string, number[]], number[]>(
    {
      "nobody grows": [["0:65>65 200:65>65", [0, 65, 300]], [0, 0, 0]],
      "one does: nothing above it nor beside it moves": [["100:65>97", [0, 100, 132, 164, 165, 400]], [0, 0, 0, 0, 32, 32]],
      "a row gives its largest, once": [["100:65>81 110:65>113 300:65>81", [130, 174, 175, 200, 364, 365]], [0, 0, 48, 48, 48, 64]],
      "a card that shrinks gives nothing": [["0:65>30", [100]], [0]],
      "no card": [["", [100]], [0]],
    },
    ([rects, at]) => (rects ? shifts(rects, at) : at.map((y) => growShift([], y))),
  );
  const bands = growBands(heights("300:65>81 0:65>113 100:24>24"));
  expect(bands).toEqual([
    { top: 0, bottom: 65, gain: 48, before: 0 }, { top: 100, bottom: 124, gain: 0, before: 48 }, { top: 300, bottom: 365, gain: 16, before: 48 },
  ]);
  // A drawn point goes back to where it was placed; one in the room a growth opens goes under the row.
  for (let y = -20; y < 500; y++) expect(growUnshift(bands, y + growShift(bands, y))).toBe(y);
  expect([64, 65, 90, 113, 114].map((y) => growUnshift(bands, y))).toEqual([64, 65, 65, 65, 66]);
  expect(growUnshift([], 7)).toBe(7);
});

it("compact cards rise by what their row can give: no two meet, nothing turns, and off again is the input", () => {
  const rects = heights("0:65>30 100:87>52 100:65>30 100:120>30 300:65>30");
  expect(compactBands(rects)).toEqual([
    { top: 0, bottom: 65, gain: 35, before: 0, rampFrom: 30 },
    { top: 100, bottom: 220, gain: 35, before: 35, rampFrom: 130 },
    { top: 300, bottom: 365, gain: 35, before: 70, rampFrom: 330 },
  ]);
  const out = compactLayout(rects, [{ id: "p", x: 3, y: 47.5 }, { id: "q", x: 9, y: 500 }]);
  expect(Object.values(out.rects)).toEqual([[0, 0, 30], [260, 65, 52], [520, 65, 30], [780, 65, 30], [1040, 230, 30]].map(([x, y, h]) => ({ x, y, w: 208, h })));
  expect(out.points).toEqual({ p: { x: 3, y: 30 }, q: { x: 9, y: 395 } });
  expect(compactLayout(rects).points).toEqual({});
  // End is no taller: its row stays, and so does what is under it.
  expect(Object.values(compactLayout(heights("0:65>30 0:24>24 100:65>30")).rects).map((r) => r.y)).toEqual([0, 0, 100]);
  expect(compactLayout([], [{ id: "p", x: 1, y: 2 }]).points.p).toEqual({ x: 1, y: 2 });

  // The same promises on random columns of cards, markers and notes (seeded: every run draws the same ones).
  const random = (seed: number) => () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const under = (p: Point, r: { x: number; y: number; w: number; h: number }) => p.x > r.x && p.x < r.x + r.w && p.y > r.y && p.y < r.y + r.h;
  for (let seed = 1; seed <= 1000; seed++) {
    const next = random(seed);
    const cards: CompactRect[] = [];
    for (let c = 0; c < 1 + (seed % 5); c++) {
      let y = Math.floor(next() * 200);
      for (let i = 0; i < 1 + (seed % 8); i++) {
        const kind = next();
        const [h, hCompact] = kind < 0.6 ? [65, 30] : kind < 0.75 ? [87, 52] : kind < 0.9 ? [24, 24] : [90, 90];
        cards.push({ id: `${c}-${i}`, x: c * 260 + Math.floor(next() * 30), y, w: 208, h, hCompact });
        y += h + 10 + Math.floor(next() * 120);
      }
    }
    const labels = Array.from({ length: 20 }, (_, i) => ({ id: `l${i}`, x: Math.floor(next() * 1300), y: Math.floor(next() * 1500) })).filter((p) => !cards.some((r) => under(p, r)));
    const moved = compactLayout(cards, labels);
    const boxes = Object.values(moved.rects);
    const bands = compactBands(cards);
    const order = Array.from({ length: 200 }, (_, i) => i * 7 - 50).map((y) => y - compactShift(bands, y));
    expect(
      {
        overlaps: boxes.some((a, i) => boxes.slice(i + 1).some((b) => boxesOverlap(a, b))),
        covered: labels.filter((p) => boxes.some((r) => under(moved.points[p.id], r))),
        turned: order.some((y, i) => i > 0 && y < order[i - 1]),
        moved: Object.values(compactLayout(cards.map((r) => ({ ...r, hCompact: r.h }))).rects).some((r, i) => r.y !== cards[i].y || r.h !== cards[i].h),
      },
      `seed ${seed}`,
    ).toEqual({ overlaps: false, covered: [], turned: false, moved: false });
  }
});

afterEach(() => { document.body.innerHTML = ""; });

it("a tour asks the canvas on screen for its cards, together, moved into frame and never magnified", () => {
  const [first, second] = [vi.fn(), vi.fn()];
  revealCanvasNodes(["nobody listens"]);
  const offFirst = registerCanvasReveal(first);
  revealCanvasNodes(["a", "b"]);
  revealCanvasNodes([]);
  const offSecond = registerCanvasReveal(second);
  offFirst(); // The canvas that left last must not silence the one that came.
  revealCanvasNodes(["c"]);
  offSecond();
  revealCanvasNodes(["d"]);
  expect([first.mock.calls, second.mock.calls]).toEqual([[[["a", "b"]]], [[["c"]]]]);
  document.body.innerHTML = `<div class="react-flow__node" data-id="n1"><button>x</button></div><p>y</p><div class="react-flow__node"></div>`;
  expect([...document.body.querySelectorAll("*")].map(canvasNodeIdOf)).toEqual(["n1", "n1", null, null]);

  expect(unionRect([])).toBeNull();
  expect(unionRect([box("10,20 100x50"), { x: 300, y: -10, width: 40, height: 40 }])).toEqual({ x: 10, y: -10, width: 330, height: 80 });

  // Where the box ends up in a frame of 800 × 600, 48 px kept for the toolbar and 24 on the other sides.
  table(
    {
      "in frame": [["0,0,1", "100,100 200x80"], null],
      "in frame, zoomed out": [["0,0,0.5", "1000,800 200x80"], null],
      "cut by half a pixel": [["-0.4,0,1", "0,0 800x600"], null],
      "cut on the right": [["0,0,1", "700,100 200x80"], "×1 300..500 272..352"],
      "cut on the left": [["-150,0,1", "100,100 200x80"], "×1 300..500 272..352"],
      "cut above": [["0,-150,1", "100,100 200x80"], "×1 300..500 272..352"],
      "cut below": [["0,450,1", "100,100 200x80"], "×1 300..500 272..352"],
      "too wide: just fits": [["0,0,1.2", "0,0 1504x100"], "×0.5 24..776 287..337"],
      "too tall: clear of the toolbar": [["0,0,1.2", "0,0 100x1056"], "×0.5 375..425 48..576"],
      "far too wide: the smallest zoom": [["0,0,1", "0,0 100000x100"], "×0.25 -12100..12900 300..325"],
      "small, zoomed out: no closer": [["-5000,0,0.5", "0,0 50x50"], "×0.5 388..413 300..325"],
      "a point": [["-10,0,1", "0,0 0x0"], "×1 400..400 312..312"],
    } as Record<string, [[string, string], string | null]>,
    ([view, target]) => {
      const [x, y, zoom] = view.split(",").map(Number);
      const b = box(target);
      const next = revealViewport({ x, y, zoom }, { width: 800, height: 600 }, b, { top: 48, right: 24, bottom: 24, left: 24 }, 0.25);
      const on = (from: number, size: number, shift: number) => [from, from + size].map((v) => Math.round(v * next!.zoom + shift)).join("..");
      return next && `×${next.zoom} ${on(b.x, b.width, next.x)} ${on(b.y, b.height, next.y)}`;
    },
  );
});

it("a run opens on its live node, unless something else was opened on purpose", () => {
  const live = ["running", "awaiting_user"] as const;
  const still = ["paused", "completed", "failed", "skipped", "halted", "archived", "waiting_for_runner", "preparing"] as const;
  const snaps = (kind: Parameters<typeof shouldAutoSnapToLiveNode>[0], hasNode = false) =>
    [...live, ...still].filter((status) => shouldAutoSnapToLiveNode(kind, hasNode, status));
  expect({ none: snaps("none"), "a node without its id": snaps("node"), node: snaps("node", true) }).toEqual({ none: live, "a node without its id": live, node: [] });
  for (const kind of ["region", "edge", "note", "run"] as const) expect([kind, snaps(kind)]).toEqual([kind, []]);
});
