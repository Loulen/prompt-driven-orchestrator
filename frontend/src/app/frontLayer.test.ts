import { describe, expect, it } from "vitest";
import { layersBehind } from "./frontLayer";

describe("layersBehind", () => {
  it.each([
    // front, newRunOpen, surfaceOpen → what is behind
    ["surface", true, true, { newRun: true, surface: false }],
    ["newRun", true, true, { newRun: false, surface: true }],
    // Alone, or with neither open, nothing is behind, whatever was opened last.
    ["surface", true, false, { newRun: false, surface: false }],
    ["newRun", true, false, { newRun: false, surface: false }],
    ["surface", false, true, { newRun: false, surface: false }],
    ["newRun", false, true, { newRun: false, surface: false }],
    ["surface", false, false, { newRun: false, surface: false }],
    ["newRun", false, false, { newRun: false, surface: false }],
  ] as const)("last opened %s, New Run open %s, a surface open %s", (front, newRunOpen, surfaceOpen, behind) => {
    expect(layersBehind({ front, newRunOpen, surfaceOpen })).toEqual(behind);
  });
});
