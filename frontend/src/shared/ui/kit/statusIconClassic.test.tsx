/**
 * Seam 1 of CORE-459: « Gear status icons » off, every Status icon goes back to
 * the lucide glyph of before CORE-318, running a spinner that turns — never
 * under reduced-motion. On (the default), the gear. The word, the tone and the
 * size are the same in both.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { NodeStatus } from "../../generated/NodeStatus";
import type { RunStatus } from "../../generated/RunStatus";
import { StatusIcon, ToneIcon } from "./tone";
import { NODE_STATUS, RUN_STATUS } from "./statusMeta";
import { drawGearStatusIcons } from "./gearStatusIcons";
import { TONE_VAR } from "./tones";

const CSS = readFileSync(join(import.meta.dirname, "kit.css"), "utf8");

/** The lucide icon each status wore before CORE-318 (29a96e62). */
const RUN_ICONS: Record<RunStatus | "stalled", string> = {
  running: "lucide-loader-circle",
  awaiting_user: "lucide-circle-question-mark",
  completed: "lucide-circle-check",
  failed: "lucide-circle-x",
  skipped: "lucide-circle-arrow-right",
  halted: "lucide-circle-stop",
  paused: "lucide-circle-pause",
  waiting_for_runner: "lucide-hourglass",
  preparing: "lucide-circle",
  archived: "lucide-archive",
  stalled: "lucide-hourglass",
};

const NODE_ICONS: Record<NodeStatus, string> = {
  pending: "lucide-circle",
  waiting: "lucide-hourglass",
  running: "lucide-loader-circle",
  awaiting_user: "lucide-circle-question-mark",
  completed: "lucide-circle-check",
  skipped: "lucide-circle-arrow-right",
  failed: "lucide-circle-x",
  stopped: "lucide-circle-stop",
  stale: "lucide-clock",
  interrupted: "lucide-circle-slash",
};

afterEach(() => drawGearStatusIcons(false));

describe("StatusIcon — « Gear status icons » off (CORE-459)", () => {
  it("draws every Run status as its glyph of before, named, in its tone; only running spins", () => {
    drawGearStatusIcons(false);
    for (const [status, icon] of Object.entries(RUN_ICONS) as [RunStatus | "stalled", string][]) {
      const { container, getByRole, unmount } = render(<StatusIcon kind="run" status={status} size="sm" />);
      const svg = container.querySelector("svg")!;
      expect(svg, status).toHaveClass(icon);
      expect(svg.hasAttribute("data-status-glyph"), status).toBe(false);
      expect(getByRole("img"), status).toHaveAccessibleName(RUN_STATUS[status].label);
      expect(svg.getAttribute("stroke"), status).toBe(TONE_VAR[RUN_STATUS[status].tone]);
      expect(svg.getAttribute("width"), status).toBe("12");
      expect(svg.classList.contains("d-status-spinner"), status).toBe(status === "running");
      expect(svg.querySelector(".d-status-spin"), status).toBeNull();
      unmount();
    }
  });

  it("draws every node status as its glyph of before; a pending node is a plain circle", () => {
    drawGearStatusIcons(false);
    for (const [status, icon] of Object.entries(NODE_ICONS) as [NodeStatus, string][]) {
      const { container, getByRole, unmount } = render(<StatusIcon kind="node" status={status} />);
      const svg = container.querySelector("svg")!;
      expect(svg, status).toHaveClass(icon);
      expect(getByRole("img"), status).toHaveAccessibleName(NODE_STATUS[status].label);
      expect(svg.getAttribute("stroke"), status).toBe(TONE_VAR[NODE_STATUS[status].tone]);
      expect(svg.classList.contains("d-status-spinner"), status).toBe(status === "running");
      unmount();
    }
  });

  it("draws a tone as its icon of before, and ToneIcon too; a fixed shape is unchanged", () => {
    drawGearStatusIcons(false);
    const { container } = render(
      <>
        <StatusIcon kind="tone" status="blocked" label="Degraded" />
        <ToneIcon tone="running" />
        <StatusIcon kind="tone" status="running" shape="doing" label="Doing" />
      </>,
    );
    const [tone, toneIcon, shape] = [...container.querySelectorAll("svg")];
    expect(tone).toHaveClass("lucide-triangle-alert");
    expect(tone).toHaveAccessibleName("Degraded");
    expect(toneIcon).toHaveClass("lucide-loader-circle", "d-status-spinner");
    expect(toneIcon).toHaveAttribute("aria-hidden", "true");
    expect(shape).toHaveClass("lucide-circle-dot");
    expect(shape).not.toHaveClass("d-status-spinner");
  });

  it("follows the choice at once, both ways, without a remount", () => {
    // Off by default: the spinner of before.
    const { container } = render(<StatusIcon kind="run" status="running" />);
    expect(container.querySelector("svg")).toHaveClass("lucide-loader-circle", "d-status-spinner");
    act(() => drawGearStatusIcons(true));
    expect(container.querySelector("svg")).toHaveAttribute("data-status-glyph", "hub");
    expect(container.querySelector(".d-status-spin")).not.toBeNull();
    act(() => drawGearStatusIcons(false));
    expect(container.querySelector("svg")).toHaveClass("lucide-loader-circle", "d-status-spinner");
  });

  it("spins running like before, but not at all under reduced-motion; d-spin, the operations', is unchanged", () => {
    expect(CSS).toMatch(/\.d-status-spinner \{\s*animation: d-spin 1\.4s linear infinite;/);
    expect(CSS).toMatch(
      /@media \(prefers-reduced-motion: reduce\) \{\s*\.d-status-spin,\s*\.d-status-spinner \{\s*animation: none;/,
    );
    expect(CSS).toMatch(/\.d-spin \{\s*animation: d-spin 1\.4s linear infinite;/);
  });
});
