import { describe, it, expect } from "vitest";
import {
  acrossFromPill,
  conditionLabelOffset,
  conditionPillPlacement,
  conditionPillRect,
  conditionPillSpot,
  LIMIT_PILL_ORDER,
  conditionPillWidth,
  departureHeading,
  firstSegmentHeading,
  midpointAxis,
  outputLabelPlacement,
  outputLabelSlots,
  outputLabelsDefault,
  resolveOutputLabels,
  segmentAxis,
} from "./edgeLabels";
import { autoEdgeRoute } from "./edgeAutoRoute";
import type { Rect } from "./orthogonalRouter";

describe("outputLabelPlacement (#845)", () => {
  it("alternates around the base of a rightward arrow, 1st above and 2nd below", () => {
    const first = outputLabelPlacement(0, "horizontal", 1);
    const second = outputLabelPlacement(1, "horizontal", 1);
    expect(first.y).toBeLessThan(0); // above the stroke
    expect(second.y).toBeGreaterThan(0); // below it
    // Both sit the same distance clear of the stroke, and both start just past
    // the card's rim so a long port name grows along the wire, not under the card.
    expect(Math.abs(first.y)).toBe(Math.abs(second.y));
    expect(first.x).toBeGreaterThan(0);
    expect(first.align).toBe("start");
  });

  it("walks outwards in ranks: the 3rd goes beyond the 1st, the 4th beyond the 2nd", () => {
    const [a, b, c, d] = [0, 1, 2, 3].map((i) => outputLabelPlacement(i, "horizontal", 1));
    expect(Math.abs(c.y)).toBeGreaterThan(Math.abs(a.y));
    expect(Math.abs(d.y)).toBeGreaterThan(Math.abs(b.y));
    // …and stays on its own side of the stroke.
    expect(Math.sign(c.y)).toBe(Math.sign(a.y));
    expect(Math.sign(d.y)).toBe(Math.sign(b.y));
  });

  it("grows leftwards from the rim when the arrow leaves to the left", () => {
    const left = outputLabelPlacement(0, "horizontal", -1);
    expect(left.x).toBeLessThan(0);
    expect(left.align).toBe("end");
  });

  it("swaps the axes when the arrow leaves vertically — labels left and right of the stroke", () => {
    const first = outputLabelPlacement(0, "vertical", 1);
    const second = outputLabelPlacement(1, "vertical", 1);
    expect(first.x).toBeLessThan(0);
    expect(second.x).toBeGreaterThan(0);
    // Both sit DOWN the wire (dir = +1), clear of the card.
    expect(first.y).toBeGreaterThan(0);
    expect(second.y).toBe(first.y);
    expect(first.align).toBe("end");
    expect(second.align).toBe("start");
  });

  it("walks further ranks DOWN a vertical wire, so a wide tag never lands on the previous one", () => {
    const [a, b, c, d] = [0, 1, 2, 3].map((i) => outputLabelPlacement(i, "vertical", 1));
    // same side, same column — the rank moves along the wire, by a full line
    expect(c.x).toBe(a.x);
    expect(d.x).toBe(b.x);
    expect(c.y - a.y).toBeGreaterThanOrEqual(15);
    expect(d.y - b.y).toBeGreaterThanOrEqual(15);
    expect(outputLabelPlacement(2, "vertical", -1).y).toBeLessThan(
      outputLabelPlacement(0, "vertical", -1).y,
    );
  });

  it("sends the labels up the wire when the arrow leaves upwards", () => {
    expect(outputLabelPlacement(0, "vertical", -1).y).toBeLessThan(0);
  });
});

describe("outputLabelsDefault / resolveOutputLabels (#845)", () => {
  it("shows the names only when the source declares two or more outputs", () => {
    expect(outputLabelsDefault(0)).toBe(false);
    expect(outputLabelsDefault(1)).toBe(false);
    expect(outputLabelsDefault(2)).toBe(true);
    expect(outputLabelsDefault(5)).toBe(true);
  });

  it("falls back to the count only while the edge has no explicit toggle", () => {
    expect(resolveOutputLabels(undefined, 2)).toBe(true);
    expect(resolveOutputLabels(null, 1)).toBe(false);
  });

  it("lets an explicit toggle win, both ways", () => {
    // The `false` case is the one that matters: it is what "I turned them off"
    // means on a node that declares two outputs.
    expect(resolveOutputLabels(false, 3)).toBe(false);
    expect(resolveOutputLabels(true, 1)).toBe(true);
  });
});

describe("conditionLabelOffset (#845)", () => {
  it("nudges the pill off the stroke, perpendicular to the segment it sits on", () => {
    // Straddling the stroke put the pill exactly on the midpoint segment handle,
    // which then could not be grabbed at all.
    const onHorizontal = conditionLabelOffset("horizontal");
    expect(onHorizontal.x).toBe(0);
    expect(onHorizontal.y).not.toBe(0);

    const onVertical = conditionLabelOffset("vertical");
    expect(onVertical.y).toBe(0);
    expect(onVertical.x).not.toBe(0);
  });
});

describe("conditionPillPlacement", () => {
  const card = (x: number, y: number) => ({ x, y, width: 208, height: 60 });

  it("keeps the full width, centred, when no card sits beside the pill", () => {
    expect(conditionPillPlacement({ x: 0, y: 0 }, [card(0, 200)], "verdict = PASS")).toEqual({ x: 0, maxWidth: 220 });
  });

  it("shrinks to the gap between two cards side by side, a margin each side", () => {
    // Cards 300 px apart leave a 92 px gap; the pill sits mid-gap above the wire.
    const { maxWidth } = conditionPillPlacement({ x: 254, y: 15 }, [card(0, 0), card(300, 0)], "x".repeat(40));
    expect(maxWidth).toBe(92 - 2 * 4);
  });

  it("slides into the gap rather than shrinking when it sits off-centre", () => {
    const pill = conditionPillPlacement({ x: 216, y: 15 }, [card(0, 0), card(300, 0)], "x".repeat(40));
    expect(pill.maxWidth).toBe(84);
    expect(pill.x).toBe(254);
  });

  it("keeps a short condition where it is when it fits", () => {
    const pill = conditionPillPlacement({ x: 254, y: 15 }, [card(0, 0), card(300, 0)], "ok");
    expect(pill.x).toBe(254);
  });

  it("moves off a card it was dropped against instead of shrinking to a few characters", () => {
    // A condition pinned 2 px right of a card, nothing further right.
    const label = "Verdict = Fail";
    const pill = conditionPillPlacement({ x: 210, y: 15 }, [card(0, 0)], label);
    expect(pill.maxWidth).toBe(220);
    const width = Math.min(220, conditionPillWidth(label));
    expect(pill.x - width / 2).toBeGreaterThanOrEqual(208 + 4);
  });

  it("ignores cards above or below the pill's line", () => {
    expect(conditionPillPlacement({ x: 254, y: 120 }, [card(0, 0), card(300, 0)], "a").maxWidth).toBe(220);
  });

  it("never goes under a floor that still shows a few characters", () => {
    expect(conditionPillPlacement({ x: 210, y: 15 }, [card(0, 0), card(212, 0)], "verdict").maxWidth).toBe(40);
  });
});

describe("conditionPillSpot", () => {
  const overlaps = (a: Rect, b: Rect) =>
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

  it("sits at the midpoint, nudged off the stroke, when nothing is in the way", () => {
    const points = [
      { x: 0, y: 0 },
      { x: 200, y: 0 },
    ];
    const spot = conditionPillSpot(points, [], "Verdict = Pass", []);
    expect(spot.at).toEqual({ x: 100, y: -15 });
    expect(spot.wire).toEqual({ x: 100, y: 0 });
  });

  it("moves to the other side of the stroke when another pill holds the default spot", () => {
    const points = [
      { x: 0, y: 0 },
      { x: 200, y: 0 },
    ];
    const taken = conditionPillRect({ x: 100, y: -15 }, [], "Verdict = Fail");
    const spot = conditionPillSpot(points, [], "Verdict = Pass", [taken]);
    expect(spot.at).toEqual({ x: 100, y: 15 });
  });

  it("slides along the wire when both sides of the midpoint are held", () => {
    const points = [
      { x: 0, y: 0 },
      { x: 400, y: 0 },
    ];
    const taken = [
      conditionPillRect({ x: 200, y: -15 }, [], "Verdict = Fail"),
      conditionPillRect({ x: 200, y: 15 }, [], "Verdict = Fail"),
    ];
    const spot = conditionPillSpot(points, [], "ok", taken);
    const box = conditionPillRect(spot.at, [], "ok");
    expect(taken.some((t) => overlaps(t, box))).toBe(false);
    expect(spot.wire.y).toBe(0);
  });

  it("« limit reached » keeps off the pill of the exit to the same node, which runs beside it", () => {
    const [ship, y] = [600, 0];
    const exit = [{ x: 300, y: 200 }, { x: 450, y: 200 }, { x: 450, y }, { x: ship, y }];
    const limit = [{ x: 320, y: 220 }, { x: 450, y: 220 }, { x: 450, y: y + 4 }, { x: ship, y: y + 4 }];
    const pass = conditionPillRect(conditionPillSpot(exit, [], "verdict = PASS", []).at, [], "verdict = PASS");
    const text = "limit reached  ";
    const reached = conditionPillSpot(limit, [], text, [], LIMIT_PILL_ORDER);
    const box = conditionPillRect(reached.at, [], text);
    expect(overlaps(box, pass)).toBe(false);
    // Under its own wire: above it, it would read as the label of the exit.
    expect(box.y).toBeGreaterThan(limit[0].y);
  });

  // A column (implementer, tester, Ship It) with End below, the first two in a
  // loop. The tester's `Pass` edge to Ship It carries a pill pinned under the
  // tester; its automatic edge to End skips Ship It, and its first run passes
  // right under that pinned pill.
  const implementer = { x: 320, y: 173, width: 208, height: 65 };
  const tester = { x: 327, y: 265, width: 208, height: 65 };
  const shipIt = { x: 327, y: 385, width: 208, height: 65 };
  const end = { x: 330, y: 476, width: 55, height: 24 };
  const loop = { x: 296, y: 140, width: 264, height: 215, region: true };
  const cards = [implementer, tester, shipIt, end];
  const label = "Verdict = minor_changes_left";

  for (const step of [20, 30, 40]) {
    it(`keeps an automatic pill off a pinned one and off the cards (step ${step})`, () => {
      const points = autoEdgeRoute({
        source: { x: 431, y: 330 },
        target: { x: 330, y: 488 },
        sourceSide: "bottom",
        targetSide: "left",
        sourceRect: tester,
        targetRect: end,
        obstacles: [implementer, shipIt, loop],
        step,
      });
      const pinned = conditionPillRect({ x: 399, y: 346 }, cards, "Verdict = Pass");
      const spot = conditionPillSpot(points, cards, label, [pinned]);
      const box = conditionPillRect(spot.at, cards, label);
      expect(overlaps(box, pinned)).toBe(false);
      for (const c of cards) expect(overlaps(box, c)).toBe(false);
      // The pill still names this wire: it sits beside it.
      expect(Math.abs(spot.at.x - spot.wire.x) + Math.abs(spot.at.y - spot.wire.y)).toBe(15);
    });
  }
});

describe("segmentAxis / firstSegmentHeading", () => {
  it("reads a segment's orientation, and nothing from a degenerate one", () => {
    expect(segmentAxis({ x: 0, y: 0 }, { x: 10, y: 0 })).toBe("horizontal");
    expect(segmentAxis({ x: 0, y: 0 }, { x: 0, y: 10 })).toBe("vertical");
    expect(segmentAxis({ x: 5, y: 5 }, { x: 5, y: 5 })).toBeNull();
  });

  it("reports the first segment's axis and direction", () => {
    expect(firstSegmentHeading([{ x: 0, y: 0 }, { x: 40, y: 0 }])).toEqual({
      axis: "horizontal",
      dir: 1,
    });
    expect(firstSegmentHeading([{ x: 40, y: 0 }, { x: 0, y: 0 }])).toEqual({
      axis: "horizontal",
      dir: -1,
    });
    expect(firstSegmentHeading([{ x: 0, y: 0 }, { x: 0, y: -40 }])).toEqual({
      axis: "vertical",
      dir: -1,
    });
  });

  it("reads a degenerate path as leaving rightwards", () => {
    expect(firstSegmentHeading([{ x: 7, y: 7 }])).toEqual({ axis: "horizontal", dir: 1 });
    expect(firstSegmentHeading([])).toEqual({ axis: "horizontal", dir: 1 });
  });
});

describe("midpointAxis", () => {
  const path = [
    { x: 0, y: 0 },
    { x: 100, y: 0 },
    { x: 100, y: 100 },
  ];

  it("reports the orientation of the segment the midpoint falls on", () => {
    expect(midpointAxis(path, { x: 50, y: 0 })).toBe("horizontal");
    expect(midpointAxis(path, { x: 100, y: 50 })).toBe("vertical");
  });

  it("falls back to horizontal for a point off the path", () => {
    expect(midpointAxis(path, { x: -500, y: -500 })).toBe("horizontal");
  });
});

describe("departureHeading", () => {
  it("reads the departure from the source card's side, not the first segment", () => {
    // FP #845 finding: an edge leaving the BOTTOM rim that jogs 26 px sideways
    // has a horizontal first segment. Read against it, label 0 went "above" the
    // start point — back inside the card, over the node's name.
    const jog = [
      { x: 0, y: 0 },
      { x: 26, y: 0 },
      { x: 26, y: 120 },
    ];
    const heading = departureHeading("bottom", jog);
    expect(heading).toEqual({ axis: "vertical", dir: 1 });
    // Both of the first two labels land below the rim (y > 0), out of the card.
    for (const i of [0, 1]) {
      expect(outputLabelPlacement(i, heading.axis, heading.dir).y).toBeGreaterThan(0);
    }
  });

  it("maps every side to the way out of the card", () => {
    expect(departureHeading("right", [])).toEqual({ axis: "horizontal", dir: 1 });
    expect(departureHeading("left", [])).toEqual({ axis: "horizontal", dir: -1 });
    expect(departureHeading("top", [])).toEqual({ axis: "vertical", dir: -1 });
  });

  it("falls back to the first segment when the side is unknown", () => {
    const up = [
      { x: 0, y: 0 },
      { x: 0, y: -40 },
    ];
    expect(departureHeading(undefined, up)).toEqual(firstSegmentHeading(up));
  });
});

describe("outputLabelSlots", () => {
  it("numbers the labels across edges that leave from the same point", () => {
    // FP #845 finding: two edges fanning out of `designer.spec` both placed
    // their tag at slot 0 — pixel on pixel.
    expect(
      outputLabelSlots([
        { departure: "designer/spec", labelCount: 2 },
        { departure: "designer/spec", labelCount: 1 },
        { departure: "builder/out", labelCount: 1 },
        { departure: "designer/spec", labelCount: 1 },
      ]),
    ).toEqual([0, 2, 0, 3]);
  });

  it("gives no slot to an edge whose labels are hidden", () => {
    expect(
      outputLabelSlots([
        { departure: "a/x", labelCount: 0 },
        { departure: "a/x", labelCount: 1 },
      ]),
    ).toEqual([0, 0]);
  });
});

describe("acrossFromPill", () => {
  const points = [{ x: 0, y: 0 }, { x: 200, y: 0 }];

  it("takes the other side of the wire", () => {
    expect(acrossFromPill(points, { at: { x: 100, y: -15 }, wire: { x: 100, y: 0 } })).toEqual({ x: 100, y: 30 });
  });

  it("leaves the wire to a pill that sits on it", () => {
    const wire = { x: 100, y: 0 };
    expect(Math.abs(acrossFromPill(points, { at: wire, wire }).y)).toBe(30);
  });
});
