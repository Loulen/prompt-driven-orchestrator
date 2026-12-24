import { act, fireEvent } from "@testing-library/react";
import { vi } from "vitest";
import { settled } from "./hands";

/** The colours a chart paints with, read from the page: `#00000n` is the n-th token given. */
export function paint(tokens: readonly string[], from = 1) {
  tokens.forEach((token, i) => document.documentElement.style.setProperty(token, `#0000${(from + i).toString(16).padStart(2, "0")}`));
  return () => tokens.forEach((token) => document.documentElement.style.removeProperty(token));
}

/** Charts are drawn by recharts itself, in a box of this size: a page without layout gives them none. */
export function layChartsOut(width = 400, height = 200) {
  const rect = Element.prototype.getBoundingClientRect;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (!this.closest(".recharts-responsive-container")) return rect.call(this);
    return { width, height, left: 0, top: 0, right: width, bottom: height, x: 0, y: 0 } as DOMRect;
  });
}

const near = (path: string) => path.replace(/\s+/g, " ").replace(/-?\d+(\.\d+)?/g, (n) => String(Math.round(Number(n))));
/** What a chart draws: the words of its axes, then each bar, line, slice or point by its name, colour and place. */
export function drawing(chart: Element) {
  const ticks = (axis: string) => [...chart.querySelectorAll(`.recharts-${axis}-tick-labels .recharts-cartesian-axis-tick-value`)].map((t) => t.textContent).join(" ");
  const shapes = [...chart.querySelectorAll("path.recharts-rectangle, path.recharts-line-curve, path.recharts-sector, path.recharts-symbols")].map((shape) => {
    const [name, colour] = [shape.getAttribute("name"), shape.classList.contains("recharts-line-curve") ? shape.getAttribute("stroke") : shape.getAttribute("fill")];
    if (shape.classList.contains("recharts-rectangle")) return `${name} ${colour} at ${near(shape.getAttribute("x")!)}, ${near(shape.getAttribute("height")!)} high`;
    if (shape.classList.contains("recharts-symbols")) return `${colour} ${near(shape.getAttribute("transform") ?? "")}`;
    return `${name} ${colour} ${near(shape.getAttribute("d")!)}`;
  });
  const dots = chart.querySelectorAll("circle.recharts-dot").length;
  return [`x: ${ticks("xAxis")}`, `y: ${ticks("yAxis")}`, ...shapes, ...(dots ? [`${dots} dots`] : [])];
}
/** The mouse stops over a chart: `x` px from its left edge, or on the first shape `on` names. */
export async function over(chart: Element, on: number | string) {
  const plot = chart.querySelector(".recharts-wrapper")!;
  act(() => void (typeof on === "string" ? fireEvent.mouseOver(chart.querySelector(on)!) : fireEvent.mouseMove(plot, { clientX: on, clientY: 80 })));
  await settled();
}
export async function leave(chart: Element, on: number | string) {
  const plot = chart.querySelector(".recharts-wrapper")!;
  act(() => void (typeof on === "string" ? fireEvent.mouseOut(chart.querySelector(on)!) : fireEvent.mouseLeave(plot)));
  await settled();
}
