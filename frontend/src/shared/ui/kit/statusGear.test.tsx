/**
 * Seam 1 of CORE-318: the Status icon is a gear in the status's tone, the
 * status's glyph in its centre; only running turns, in phase, never under
 * reduced-motion. Shapes and the neutral tone keep their circles.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi, beforeEach } from "vitest";
import type { NodeStatus } from "../../generated/NodeStatus";
import type { RunStatus } from "../../generated/RunStatus";
import { StatusIcon, ToneIcon, ToneSymbol } from "./tone";
import { NODE_STATUS, RUN_STATUS } from "./statusMeta";
import { gearPhaseDelay, GEAR_TURN_MS } from "./statusGlyph";
import { TONE_VAR } from "./tones";
import { drawGearStatusIcons } from "./gearStatusIcons";

const CSS = readFileSync(join(import.meta.dirname, "kit.css"), "utf8");

const RUN_GLYPHS: Record<RunStatus | "stalled", string> = {
  running: "hub",
  awaiting_user: "question",
  completed: "check",
  failed: "cross",
  skipped: "arrow",
  halted: "stop",
  paused: "pause",
  waiting_for_runner: "hourglass",
  preparing: "none",
  archived: "archive",
  stalled: "hourglass",
};

const NODE_GLYPHS: Record<NodeStatus, string> = {
  pending: "none",
  waiting: "hourglass",
  running: "hub",
  awaiting_user: "question",
  completed: "check",
  skipped: "arrow",
  failed: "cross",
  stopped: "stop",
  stale: "clock",
  interrupted: "slash",
};

/** The gear of a Status icon, and what the test reads off it. */
function gearOf(container: HTMLElement) {
  const svg = container.querySelector("svg")!;
  return {
    svg,
    glyph: svg.getAttribute("data-status-glyph"),
    turning: svg.querySelector(".d-status-spin") !== null,
    // The gear's outline: the first path of lucide's `Settings`.
    hasGear: svg.querySelector('g > path[d^="M9.671 4.136"]') !== null,
    hasHub: svg.querySelector('g > circle[r="2.5"]') !== null,
    drawn: svg.children.length,
  };
}

afterEach(() => vi.useRealTimers());


// These tests draw the Status icons as gears, the « Gear status icons » option on (CORE-459: off by default).
beforeEach(() => drawGearStatusIcons(true));
afterEach(() => drawGearStatusIcons(false));

describe("StatusIcon — a gear (CORE-318)", () => {
  it("draws every Run status as a named gear in its tone, its glyph in the centre; only running turns", () => {
    for (const [status, glyph] of Object.entries(RUN_GLYPHS) as [RunStatus | "stalled", string][]) {
      const { container, getByRole, unmount } = render(<StatusIcon kind="run" status={status} size="sm" />);
      const g = gearOf(container);
      expect(getByRole("img"), status).toHaveAccessibleName(RUN_STATUS[status].label);
      expect(g.svg.querySelector("title")?.textContent, status).toBe(RUN_STATUS[status].label);
      expect(g.hasGear, status).toBe(true);
      expect(g.glyph, status).toBe(glyph);
      expect(g.svg.getAttribute("stroke"), status).toBe(TONE_VAR[RUN_STATUS[status].tone]);
      expect(g.turning, status).toBe(status === "running");
      expect(g.hasHub, status).toBe(status === "running");
      expect(g.svg.querySelector(".d-spin"), status).toBeNull();
      unmount();
    }
  });

  it("draws every node status the same way; a pending node is an empty, still gear", () => {
    for (const [status, glyph] of Object.entries(NODE_GLYPHS) as [NodeStatus, string][]) {
      const { container, getByRole, unmount } = render(<StatusIcon kind="node" status={status} />);
      const g = gearOf(container);
      expect(getByRole("img"), status).toHaveAccessibleName(NODE_STATUS[status].label);
      expect(g.hasGear, status).toBe(true);
      expect(g.glyph, status).toBe(glyph);
      expect(g.svg.getAttribute("stroke"), status).toBe(TONE_VAR[NODE_STATUS[status].tone]);
      expect(g.turning, status).toBe(status === "running");
      unmount();
    }
    const { container } = render(<StatusIcon kind="node" status="pending" />);
    // The title, then the gear's group holding its outline only: nothing in the centre.
    expect(gearOf(container).drawn).toBe(2);
    expect(container.querySelector("g")!.children).toHaveLength(1);
  });

  it("keeps the current sizes and stroke widths, and the title as its name", () => {
    const { container } = render(
      <>
        <StatusIcon kind="run" status="failed" size="sm" />
        <StatusIcon kind="run" status="failed" size={13} />
        <StatusIcon kind="run" status="failed" title="Failed: exit 1" />
      </>,
    );
    const svgs = [...container.querySelectorAll("svg")];
    expect(svgs.map((s) => [s.getAttribute("width"), s.getAttribute("stroke-width")])).toEqual([
      ["12", "2"],
      ["13", "1.5"],
      ["14", "1.5"],
    ]);
    expect(svgs[2]).toHaveAccessibleName("Failed: exit 1");
  });

  it("turns every running gear at the clock's angle, whenever it mounted", () => {
    vi.useFakeTimers();
    vi.setSystemTime(10_000 * GEAR_TURN_MS + 1234);
    const { container, rerender } = render(<StatusIcon kind="run" status="completed" />);
    rerender(<StatusIcon kind="run" status="running" />);
    expect(container.querySelector<SVGGElement>(".d-status-spin")!.style.animationDelay).toBe("-1234ms");
    expect(gearPhaseDelay(GEAR_TURN_MS * 3 + 5)).toBe("-5ms");
  });

  it("starts every running gear's animation at the timeline's origin, however late it actually started", () => {
    const spins: { animationName: string; startTime: number | null }[] = [];
    type Spin = { animationName: string; startTime: number | null };
    const getAnimations = vi.fn(function (this: Element): Spin[] {
      const a: Spin = { animationName: this.classList.contains("d-status-spin") ? "d-status-spin" : "other", startTime: 812 };
      spins.push(a);
      return [a];
    });
    Object.defineProperty(Element.prototype, "getAnimations", { value: getAnimations, configurable: true });
    try {
      const { container } = render(
        <>
          <StatusIcon kind="run" status="running" />
          <StatusIcon kind="node" status="running" size={13} />
        </>,
      );
      const gears = [...container.querySelectorAll<SVGGElement>(".d-status-spin")];
      expect(gears).toHaveLength(2);
      expect(spins.map((a) => a.startTime)).toEqual([0, 0]);
      expect(gears.map((g) => g.style.animationDelay)).toEqual(["", ""]);

      // Its animation restarts later (shown again after display: none): back to the shared angle.
      const late: Spin = { animationName: "d-status-spin", startTime: 4321 };
      getAnimations.mockImplementation(() => [late]);
      const start = new Event("animationstart", { bubbles: true });
      Object.defineProperty(start, "animationName", { value: "d-status-spin" });
      gears[0].dispatchEvent(start);
      expect(late.startTime).toBe(0);
    } finally {
      delete (Element.prototype as { getAnimations?: unknown }).getAnimations;
    }
  });

  it("stops dead when the status changes", () => {
    const { container, rerender } = render(<StatusIcon kind="run" status="running" />);
    rerender(<StatusIcon kind="run" status="completed" />);
    expect(container.querySelector(".d-status-spin")).toBeNull();
    expect(gearOf(container).glyph).toBe("check");
  });

  it("turns slowly with its own keyframe, and not at all under reduced-motion; d-spin is unchanged", () => {
    expect(CSS).toMatch(/\.d-status-spin \{\s*animation: d-status-spin 4s linear infinite;/);
    expect(CSS).toMatch(/@media \(prefers-reduced-motion: reduce\) \{\s*\.d-status-spin,[^{]*\{\s*animation: none;/);
    expect(CSS).toMatch(/\.d-spin \{\s*animation: d-spin 1\.4s linear infinite;/);
  });

  it("draws a tone without shape as the tone's gear; the neutral tone and a message's symbol keep their lucide icons", () => {
    const { container } = render(
      <>
        <StatusIcon kind="tone" status="failed" label="Last fire failed" />
        <ToneIcon tone="done" />
        <ToneIcon tone="neutral" />
        <ToneSymbol tone="blocked" />
      </>,
    );
    const [tone, toneIcon, neutral, symbol] = [...container.querySelectorAll("svg")];
    expect(tone).toHaveAttribute("data-status-glyph", "cross");
    expect(tone).toHaveAccessibleName("Last fire failed");
    expect(toneIcon).toHaveAttribute("data-status-glyph", "check");
    expect(toneIcon).toHaveAttribute("aria-hidden", "true");
    expect(neutral).toHaveClass("lucide-circle");
    expect(neutral.hasAttribute("data-status-glyph")).toBe(false);
    expect(symbol).toHaveClass("lucide-triangle-alert");
  });
});
