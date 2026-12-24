import { afterEach, expect, it, vi } from "vitest";
import { table } from "../test/table";
import { formatColor, parseColor } from "./colorValue";
import { contrastRatio } from "./contrast";
import { cssColor, cssToken } from "./cssColor";
import { resetTextWidth, uiTextWidth } from "./textWidth";

const root = document.documentElement;
afterEach(() => {
  root.style.cssText = "";
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  resetTextWidth();
});

it("reads every colour form of the palette and of a computed style, and nothing else", () => {
  const rgba = (value: string) => {
    const read = parseColor(value);
    return read && [read.r, read.g, read.b, read.a].map((c) => Number(c.toFixed(3)));
  };
  table(
    {
      "three digits": ["#fff", [1, 1, 1, 1]],
      "three digits, doubled one by one": ["#0f3", [0, 1, 0.2, 1]],
      "an unknown function": ["hsl(0 0% 0%)", null],
      "a name": ["rebeccapurple", null],
      "a variable": ["var(--x)", null],
      "five digits": ["#12345", null],
      "not hexadecimal": ["#12345g", null],
      "color() of another space": ["color(display-p3 1 0 0)", null],
      "OKLCH with an alpha": ["oklch(0% 0 0 / 0.45)", [0, 0, 0, 0.45]],
      "an alpha in percent": ["rgb(0 0 0 / 45%)", [0, 0, 0, 0.45]],
      "no space around the slash": ["rgb(0 0 0/45%)", [0, 0, 0, 0.45]],
      "channels in percent": ["rgb(100%, 0%, 20%)", [1, 0, 0.2, 1]],
      "a chroma in percent, of 0.4": ["oklch(50% 50% 0)", rgba("oklch(50% 0.2 0)")],
      "no hue": ["oklch(50% 0 none)", rgba("oklch(0.5 0 0)")],
    },
    rgba,
  );
  table(
    {
      "hex, any case, spaces around": [" #14171D ", "#14171d"],
      "rgb()": ["rgb(20, 23, 29)", "#14171d"],
      "rgba()": ["rgba(0, 0, 0, 0.5)", "rgba(0, 0, 0, 0.5)"],
      "a lightness in percent": ["oklch(100% 0 0)", "#ffffff"],
      "a lightness as a number": ["oklch(0.5 0 0)", "#636363"],
      "the same in percent": ["oklch(50% 0 0)", "#636363"],
      "the ruby of the light theme, #911a46 in the brand's favicon": ["oklch(43.6% 0.155 5)", "#911a46"],
      "out of the gamut, clipped": ["oklch(90% 0.4 145)", "#00ff00"],
      "color(srgb …), as a browser computes a color-mix()": ["color(srgb 1 0 0 / 0.5)", "rgba(255, 0, 0, 0.5)"],
      "color(srgb …) without an alpha": ["color(srgb 0 0.2 1)", "#0033ff"],
      "an alpha rounded to three decimals": ["rgb(0 0 0 / 0.12345)", "rgba(0, 0, 0, 0.123)"],
    },
    (value) => formatColor(parseColor(value)!),
  );
});

it("measures the contrast of two opaque colours, and refuses the others", () => {
  table(
    {
      "black on white": [["#000000", "#ffffff"], 21],
      "a colour on itself": [["#10b981", "#10b981"], 1],
      "three digits": [["#fff", "#000"], 21],
      OKLCH: [["oklch(100% 0 0)", "oklch(0% 0 0)"], 21],
      "the grey just above AA for body text, 4.54:1 as published": [["#767676", "#ffffff"], 4.54],
      "a pair": [["#0f1115", "#e6e8eb"], 15.39],
      "the same pair the other way round": [["#e6e8eb", "#0f1115"], 15.39],
    },
    ([a, b]) => Number(contrastRatio(a, b).toFixed(2)),
  );
  expect(() => contrastRatio("rebeccapurple", "#fff")).toThrow("not an opaque colour: rebeccapurple");
  expect(() => contrastRatio("#fff", "rgba(0, 0, 0, 0.5)")).toThrow("not an opaque colour: rgba(0, 0, 0, 0.5)");
});

it("reads a token of the page as it is now, for what cannot take a CSS variable", () => {
  const read = (value: string) => (root.style.setProperty("--primary", value), cssColor("--primary"));
  table(
    {
      "a hex colour": ["#10b981", "#10b981"],
      "redefined by another theme": ["#03714f", "#03714f"],
      "OKLCH white": ["oklch(100% 0 0)", "#ffffff"],
      "OKLCH black": ["oklch(0% 0 0)", "#000000"],
      "a translucent colour keeps its alpha": ["oklch(0% 0 0 / 0.45)", "rgba(0, 0, 0, 0.45)"],
    },
    read,
  );
  expect([cssColor("--nowhere", "#abcdef"), cssColor("--nowhere")]).toEqual(["#abcdef", "rgb(128, 128, 128)"]);

  // A mix: the browser computes it on a probe, which does not stay on the page.
  const computed = window.getComputedStyle.bind(window);
  let mixed = "color(srgb 0.5 0 0.5)";
  vi.spyOn(window, "getComputedStyle").mockImplementation((el, pseudo) =>
    el.tagName === "SPAN" && el.isConnected && (el as HTMLElement).style.color === "var(--primary)" ? ({ color: mixed } as CSSStyleDeclaration) : computed(el, pseudo),
  );
  const size = root.childElementCount;
  expect(read("color-mix(in srgb, red, blue)")).toBe("#800080");
  mixed = "";
  expect(read("color-mix(in srgb, red, nonsense)")).toBe("rgb(128, 128, 128)");
  expect(root.childElementCount).toBe(size);

  // A length, and the width of a text in the UI's font at that size.
  root.style.setProperty("--fs-sm", " 12px ");
  root.style.setProperty("--fs-lg", "18px");
  root.style.setProperty("--font-ui", '"Archivo", sans-serif');
  expect([cssToken("--fs-sm", "9px"), cssToken("--nowhere", "9px")]).toEqual(["12px", "9px"]);

  vi.stubGlobal("OffscreenCanvas", undefined);
  resetTextWidth();
  expect(uiTextWidth("Start")).toBeNull();
  const fonts: string[] = [];
  vi.stubGlobal(
    "OffscreenCanvas",
    class {
      getContext = () => ({
        set font(f: string) {
          fonts.push(f);
        },
        measureText: (text: string) => ({ width: text.length * 5 }),
      });
    },
  );
  resetTextWidth();
  expect([uiTextWidth("Start"), uiTextWidth("End", "--fs-lg")]).toEqual([25, 15]);
  expect(fonts).toEqual(['450 12px "Archivo", sans-serif', '450 18px "Archivo", sans-serif']);
});
