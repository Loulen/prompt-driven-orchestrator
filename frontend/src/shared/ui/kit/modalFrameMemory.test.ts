import { afterEach, describe, expect, it } from "vitest";
import {
  DEFAULT_MODAL_FRAME,
  MODAL_FRAME_STORAGE_PREFIX,
  clampModalZoom,
  readModalFrame,
  resetModalFrameMemory,
  stepModalZoom,
  writeModalFrame,
} from "./modalFrameMemory";

const WINDOW = { width: 1600, height: 1000 };

afterEach(() => {
  localStorage.clear();
  resetModalFrameMemory();
});

describe("the memory of the cadre de modale", () => {
  it("gives the defaults with no key, nothing stored, or a corrupt value", () => {
    expect(readModalFrame(undefined, WINDOW)).toEqual(DEFAULT_MODAL_FRAME);
    expect(readModalFrame("bug-report", WINDOW)).toEqual(DEFAULT_MODAL_FRAME);
    localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}bug-report`, "{not json");
    expect(readModalFrame("bug-report", WINDOW)).toEqual(DEFAULT_MODAL_FRAME);
    localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}bug-report`, "42");
    expect(readModalFrame("bug-report", WINDOW)).toEqual(DEFAULT_MODAL_FRAME);
    localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}bug-report`, JSON.stringify({ width: "wide", zoom: "big", maximised: "yes" }));
    expect(readModalFrame("bug-report", WINDOW)).toEqual(DEFAULT_MODAL_FRAME);
  });

  it("gives back what was written, per key", () => {
    writeModalFrame("bug-report", { width: 900, height: 600, maximised: true, zoom: 150 });
    expect(readModalFrame("bug-report", WINDOW)).toEqual({ width: 900, height: 600, maximised: true, zoom: 150 });
    expect(readModalFrame("delete-pipeline", WINDOW)).toEqual(DEFAULT_MODAL_FRAME);
  });

  it("remembers nothing without a key", () => {
    writeModalFrame(undefined, { width: 900, maximised: false, zoom: 150 });
    expect(localStorage.length).toBe(0);
  });

  it("brings a size the window cannot hold back inside it, and a tiny one up to the minimum", () => {
    writeModalFrame("artifact", { width: 2400, height: 1400, maximised: false, zoom: 100 });
    expect(readModalFrame("artifact", { width: 1000, height: 700 })).toMatchObject({ width: 968, height: 636 });
    writeModalFrame("artifact", { width: 10, height: 10, maximised: false, zoom: 100 });
    expect(readModalFrame("artifact", WINDOW)).toMatchObject({ width: 280, height: 160 });
  });

  it("bounds the zoom to 50–200 %", () => {
    localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}k`, JSON.stringify({ zoom: 400, maximised: false }));
    expect(readModalFrame("k", WINDOW).zoom).toBe(200);
    localStorage.setItem(`${MODAL_FRAME_STORAGE_PREFIX}k`, JSON.stringify({ zoom: 10, maximised: false }));
    expect(readModalFrame("k", WINDOW).zoom).toBe(50);
    expect(clampModalZoom(Number.NaN)).toBe(100);
  });

  it("steps by 10 onto the grid, within the bounds", () => {
    expect(stepModalZoom(100, 1)).toBe(110);
    expect(stepModalZoom(100, -1)).toBe(90);
    expect(stepModalZoom(75, 1)).toBe(80);
    expect(stepModalZoom(75, -1)).toBe(70);
    expect(stepModalZoom(200, 1)).toBe(200);
    expect(stepModalZoom(50, -1)).toBe(50);
  });

  it("degrades to the session's copy when the store refuses, without an error", () => {
    const broken = {
      getItem: () => {
        throw new Error("denied");
      },
      setItem: () => {
        throw new Error("quota");
      },
    };
    expect(readModalFrame("k", WINDOW, broken)).toEqual(DEFAULT_MODAL_FRAME);
    expect(() => writeModalFrame("k", { maximised: false, zoom: 130 }, broken)).not.toThrow();
    expect(readModalFrame("k", WINDOW, broken).zoom).toBe(130);
    expect(readModalFrame("k", WINDOW, undefined).zoom).toBe(130);
  });
});
