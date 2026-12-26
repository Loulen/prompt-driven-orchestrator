import { expect, it } from "vitest";
import { type ArchLayout, type ArchSpec, type Box, layoutArchitecture, nodeHeight } from "./model/architectureLayout";

/** Where the injected diagram puts its boxes, its arrows and their words (CORE-469): the agent gives the structure only. */
const n = (id: string, group?: string, over = {}) => ({ id, title: id.toUpperCase(), group, ...over });
const e = (from: string, to: string, label?: string, kind?: "event" | "return" | "optional") => ({ from, to, label, kind });
const box = (b: Box) => `${b.x},${b.y} ${b.w}x${b.h}`;
const plan = (l: ArchLayout) => [
  `${l.width}x${l.height}`,
  ...l.groups.map((g) => `[${g.spec.id}] ${box(g)} depth ${g.depth}`),
  ...l.nodes.map((p) => `${p.spec.id} ${box(p)}`),
  ...l.edges.map((a) => `${a.spec.from}>${a.spec.to} ${a.kind} ${a.path}${a.label ? ` « ${a.spec.label} » ${a.label.x},${a.label.y}` : ""}`),
];
const LR = (spec: ArchSpec) => plan(layoutArchitecture(spec));
const TB = (spec: ArchSpec) => plan(layoutArchitecture({ ...spec, direction: "TB" }));

/** The points an arrow passes by. */
const along = (path: string) => {
  const [p, c1, c2, q] = [...path.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
  return Array.from({ length: 41 }, (_, i) => {
    const t = i / 40, m = 1 - t;
    return [0, 1].map((k) => m ** 3 * p[k] + 3 * m * m * t * c1[k] + 3 * m * t * t * c2[k] + t ** 3 * q[k]);
  });
};
const inside = (a: Box, b: Box) => a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h;
const over = (a: Box, b: Box) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

it("a flow goes left to right by the longest way to each box, or top to bottom; what shares a column is centred on the tallest", () => {
  const chain: ArchSpec = { nodes: [n("a"), n("b"), n("c")], edges: [e("a", "b"), e("b", "c"), e("a", "c")] };
  const fan: ArchSpec = { nodes: [n("a"), n("b", undefined, { description: "One sentence" }), n("c"), n("d")], edges: [e("a", "b"), e("a", "c"), e("a", "d")] };
  expect(LR(chain)).toEqual([
    "784x80",
    "a 8,34 208x38",
    "b 288,34 208x38",
    "c 568,34 208x38",
    "a>b call M216,53 C252,53 252,53 288,53",
    "b>c call M496,53 C532,53 532,53 568,53",
    "a>c call M216,53 C392,-7 392,-7 568,53",
  ]);
  expect(TB(chain)).toEqual([
    "270x242",
    "a 54,8 208x38",
    "b 54,102 208x38",
    "c 54,196 208x38",
    "a>b call M158,46 C158,74 158,74 158,102",
    "b>c call M158,140 C158,168 158,168 158,196",
    "a>c call M158,46 C-42,121 -42,121 158,196",
  ]);
  expect(LR(fan)).toEqual([
    "504x184",
    "a 8,73 208x38",
    "b 288,8 208x56",
    "c 288,82 208x38",
    "d 288,138 208x38",
    "a>b call M216,92 C252,92 252,36 288,36",
    "a>c call M216,92 C252,92 252,101 288,101",
    "a>d call M216,92 C252,92 252,157 288,157",
  ]);
  expect(TB(fan)).toEqual([
    "676x166",
    "a 234,8 208x38",
    "b 8,102 208x56",
    "c 234,102 208x38",
    "d 460,102 208x38",
    "a>b call M234,27 C210,27 240,130 216,130",
    "a>c call M338,46 C338,74 338,74 338,102",
    "a>d call M442,27 C466,27 436,121 460,121",
  ]);
  expect([LR({ nodes: [] }), LR({ nodes: [n("a")] })]).toEqual([["0x0"], ["224x54", "a 8,8 208x38"]]);
});

it("a box is as tall as its words, on 30 characters a line", () => {
  const height = (over: object) => nodeHeight({ id: "a", title: "A", ...over });
  const long = "x".repeat(31);
  expect([height({}), height({ title: "x".repeat(30) }), height({ title: long }), height({ title: "" }), height({ description: "d" }), height({ description: long }), height({ bullets: ["b", long] }), height({ badges: ["b"] }), height({ badges: [] }), height({ status: "new" }), height({ status: "new", badges: ["b"] })]).toEqual([
    38,
    38,
    54,
    38,
    56,
    70,
    80,
    60,
    38,
    60,
    60,
  ]);
});

it("a group holds its boxes and its groups, wide enough for its title; arrows between groups go from side to side", () => {
  const nested: ArchSpec = {
    groups: [{ id: "outer", title: "Outer" }, { id: "inner", title: "Inner", parent: "outer" }, { id: "empty", title: "Empty" }],
    nodes: [n("a", "inner"), n("b", "inner"), n("c", "outer"), n("d")],
    edges: [e("a", "b"), e("inner", "c"), e("b", "d"), e("outer", "a")],
  };
  expect(LR(nested)).toEqual([
    "1120x204",
    "[outer] 8,8 824x126 depth 0",
    "[inner] 22,38 516x82 depth 1",
    "[empty] 8,152 236x44 depth 0",
    "a 36,68 208x38",
    "b 316,68 208x38",
    "c 610,60 208x38",
    "d 904,83 208x38",
    "a>b call M244,87 C280,87 280,87 316,87",
    "inner>c call M538,79 C574,79 574,79 610,79",
    "b>d call M524,87 C714,147 714,162 904,102",
    "outer>a call M420,8 C420,57 140,57 140,106",
  ]);
  expect(TB(nested)).toEqual([
    "534x424",
    "[outer] 8,8 264x314 depth 0",
    "[inner] 22,38 236x176 depth 1",
    "[empty] 290,8 236x44 depth 0",
    "a 36,68 208x38",
    "b 36,162 208x38",
    "c 36,270 208x38",
    "d 163,378 208x38",
    "a>b call M140,106 C140,134 140,134 140,162",
    "inner>c call M140,214 C140,242 140,242 140,270",
    "b>d call M140,200 C260,289 387,289 267,378",
    "outer>a call M140,8 C140,57 140,57 140,106",
  ]);
});

it("whatever the agent wrote, there is a drawing: a cycle, an unknown end, a box twice, a group in itself", () => {
  const odd: ArchSpec = {
    groups: [{ id: "g1", title: "G1", parent: "g2" }, { id: "g2", title: "G2", parent: "g1" }, { id: "own", title: "Own", parent: "own" }, { id: "g1", title: "Twice" }],
    nodes: [n("a", "g1"), n("b"), n("c", "ghost"), n("a", undefined, { title: "Second" }), n("g1")],
    edges: [e("a", "b"), e("b", "a"), e("b", "a", undefined, "return"), e("a", "nowhere"), e("nowhere", "a"), e("a", "a"), e("b", "c", "then", "optional"), e("c", "b", "back", "return")],
  };
  const l = layoutArchitecture(odd);
  expect(l.nodes.map((p) => p.spec.title)).toEqual(["A", "B", "C"]);
  expect(plan(l)).toEqual([
    "840x222",
    "[g1] 8,8 264x144 depth 0",
    "[g2] 22,38 236x44 depth 1",
    "[own] 8,170 236x44 depth 0",
    "a 22,100 208x38",
    "b 344,92 208x38",
    "c 624,92 208x38",
    "a>b call M230,119 C287,119 287,111 344,111",
    "b>a call M344,111 C287,111 287,119 230,119",
    "b>a return M344,111 C287,111 287,119 230,119",
    "b>c optional M552,111 C588,111 588,111 624,111 « then » 588,105",
    "c>b return M624,111 C588,111 588,111 552,111 « back » 588,89",
  ]);
});

const SPECS: Record<string, ArchSpec> = {
  "an arrow over a box": { nodes: [n("a"), n("b"), n("c")], edges: [e("a", "b", "lays out"), e("b", "c", "polls"), e("a", "c", "sends reply")] },
  "a crowd": {
    groups: [{ id: "fe", title: "Frontend" }],
    nodes: [n("chat", "fe"), n("store", "fe"), n("layout", "fe"), n("api"), n("run")],
    edges: [e("chat", "store", "reads"), e("chat", "layout", "lays out"), e("layout", "api", "polls"), e("chat", "api", "sends reply"), e("api", "run", "streams events", "event")],
  },
  "a way back": { nodes: [n("a"), n("b"), n("c")], edges: [e("a", "b"), e("b", "c"), e("c", "a", "redirect", "return")] },
  "words longer than the way": { nodes: [n("a"), n("b")], edges: [e("a", "b", "a label much longer than the room between two boxes")] },
  "two arrows of the same ends": { nodes: [n("a"), n("b")], edges: [e("a", "b", "asks"), e("b", "a", "answers", "return"), e("a", "b", "asks again")] },
  "apart": { nodes: Array.from({ length: 6 }, (_, i) => n(`n${i}`)), edges: [e("n0", "n1"), e("n0", "n2"), e("n1", "n3")] },
};
it("no box covers another, no word is hidden, all of it is in the drawing, and an arrow crosses another box only when no way round is free (CORE-482)", () => {
  const wrong: string[] = [];
  for (const [name, spec] of Object.entries(SPECS)) {
    for (const direction of ["LR", "TB"] as const) {
      const say = (what: string) => wrong.push(`${name}, ${direction}: ${what}`);
      const l = layoutArchitecture({ ...spec, direction });
      const all = { x: 0, y: 0, w: l.width, h: l.height };
      const words = l.edges.flatMap((a) => (a.label ? [{ x: a.label.x - (a.spec.label!.length * 6 + 8) / 2, y: a.label.y - 12, w: a.spec.label!.length * 6 + 8, h: 16 }] : []));
      for (const b of [...l.nodes, ...l.groups]) if (!inside(b, all)) say(`${b.spec.id} is out of the drawing`);
      for (const w of words) if (!inside(w, all)) say("a word is out of the drawing");
      l.nodes.forEach((a, i) => l.nodes.slice(i + 1).forEach((b) => over(a, b) && say(`${a.spec.id} covers ${b.spec.id}`)));
      words.forEach((w, i) => words.slice(i + 1).forEach((v) => over(w, v) && say("two words cover each other")));
      for (const w of words) for (const b of l.nodes) if (over(w, b)) say(`${b.spec.id} hides a word`);
      for (const a of l.edges) {
        for (const [x, y] of along(a.path)) {
          if (x < 0 || y < 0 || x > l.width || y > l.height) say(`${a.spec.from}>${a.spec.to} leaves the drawing`);
          for (const b of l.nodes) if (b.spec.id !== a.spec.from && b.spec.id !== a.spec.to && x > b.x && x < b.x + b.w && y > b.y && y < b.y + b.h) say(`${a.spec.from}>${a.spec.to} crosses ${b.spec.id}`);
        }
      }
    }
  }
  expect([...new Set(wrong)]).toEqual(["apart, TB: n0>n2 crosses n4"]);
});

it("an arrow bends around the box in its way, its words above it, or where nothing hides them", () => {
  const drawn = (name: string) => [LR(SPECS[name]), TB(SPECS[name])].map((lines) => lines.filter((l) => l.includes(">")));
  expect(drawn("an arrow over a box")).toEqual([
    [
      "a>b call M216,71 C252,71 252,71 288,71 « lays out » 252,65",
      "b>c call M496,71 C532,71 532,71 568,71 « polls » 532,65",
      "a>c call M216,71 C392,11 392,11 568,71 « sends reply » 392,20",
    ],
    [
      "a>b call M195,46 C195,74 195,74 195,102 « lays out » 195,68",
      "b>c call M195,140 C195,168 195,168 195,196 « polls » 195,162",
      "a>c call M195,46 C-5,121 -5,121 195,196 « sends reply » 45,115",
    ],
  ]);
  expect(drawn("a way back")).toEqual([
    [
      "a>b call M216,71 C252,71 252,71 288,71",
      "b>c call M496,71 C532,71 532,71 568,71",
      "c>a return M568,71 C392,11 392,11 216,71 « redirect » 392,20",
    ],
    [
      "a>b call M186,46 C186,74 186,74 186,102",
      "b>c call M186,140 C186,168 186,168 186,196",
      "c>a return M186,196 C-14,121 -14,121 186,46 « redirect » 36,115",
    ],
  ]);
  expect(drawn("words longer than the way")).toEqual([
    ["a>b call M216,58 C252,58 252,58 288,58 « a label much longer than the room between two boxes » 252,20"],
    ["a>b call M165,46 C165,74 165,74 165,102 « a label much longer than the room between two boxes » 165,68"],
  ]);
  expect(drawn("two arrows of the same ends")).toEqual([
    [
      "a>b call M216,42 C252,42 252,42 288,42 « asks » 252,36",
      "b>a return M288,42 C252,42 252,42 216,42 « answers » 252,20",
      "a>b call M216,42 C252,42 252,42 288,42 « asks again » 252,52",
    ],
    [
      "a>b call M112,63.1 C112,91.1 112,91.1 112,119.1 « asks » 112,85.1",
      "b>a return M112,119.1 C112,91.1 112,91.1 112,63.1 « answers » 112,102.2",
      "a>b call M112,63.1 C112,91.1 112,91.1 112,119.1 « asks again » 112,20",
    ],
  ]);
  // Nowhere clear beside a box taller than where words may go: over the short one, where they hide the least of the tall one.
  const tall = layoutArchitecture({ nodes: [n("a"), n("b", undefined, { description: "One sentence of thirty letters. ".repeat(8) })], edges: [e("a", "b", "a label much longer than the room between two boxes")] });
  expect([tall.nodes.map(box), tall.edges.map((a) => a.label)]).toEqual([["8,73 208x38", "288,8 208x168"], [{ x: 221.1, y: 54 }]]);
});
