import { describe, expect, it, vi } from "vitest";
import { createForegroundRegistry, resolveForeground, type Surface } from "./foreground";

const target = (layer: Surface["layer"], toggle = vi.fn()) => ({ kind: "target" as const, layer, toggle });
const screen = (layer: Surface["layer"]) => ({ kind: "screen" as const, layer });

describe("resolveForeground", () => {
  it("finds nothing on an empty stack", () => {
    expect(resolveForeground([])).toBeNull();
  });

  it("aims at the highest layer, whatever the order of registration", () => {
    const terminal = target("terminal");
    const modal = target("modal");
    const lightbox = target("lightbox");
    expect(resolveForeground([lightbox, modal, terminal])).toBe(lightbox);
    expect(resolveForeground([terminal, modal])).toBe(modal);
  });

  it("aims at the last registered within a layer", () => {
    const first = target("modal");
    const second = target("modal");
    expect(resolveForeground([first, second])).toBe(second);
  });

  // CORE-544: React registers a child before its parent; the one inside is above.
  it("puts a surface inside another above it, whatever the order of registration", () => {
    const outerEl = document.createElement("div");
    const innerEl = document.createElement("div");
    outerEl.appendChild(innerEl);
    const inner = { ...target("modal"), node: () => innerEl };
    const outer = { ...target("modal"), node: () => outerEl };
    expect(resolveForeground([inner, outer])).toBe(inner);
    expect(resolveForeground([outer, inner])).toBe(inner);
    expect(resolveForeground([{ kind: "screen", layer: "modal", node: () => innerEl }, outer])).toBeNull();
  });

  it("finds nothing when a screen is on top: it hides what is under it", () => {
    expect(resolveForeground([target("terminal"), screen("modal")])).toBeNull();
    expect(resolveForeground([screen("modal"), target("modal")])).not.toBeNull();
    expect(resolveForeground([target("modal"), screen("modal")])).toBeNull();
  });

  it("hands over to the preferred surface of the target when it has one", () => {
    const diagram = target("lightbox");
    const modal = { ...target("modal"), preferred: () => diagram };
    expect(resolveForeground([modal])).toBe(diagram);
    expect(resolveForeground([{ ...modal, preferred: () => null }])).not.toBe(diagram);
  });
});

describe("createForegroundRegistry", () => {
  it("resolves among the registered surfaces, until they unregister", () => {
    const registry = createForegroundRegistry();
    const terminal = target("terminal");
    const modal = target("modal");
    const offTerminal = registry.register(terminal);
    const offModal = registry.register(modal);
    expect(registry.resolve()).toBe(modal);
    offModal();
    expect(registry.resolve()).toBe(terminal);
    offTerminal();
    expect(registry.resolve()).toBeNull();
  });

  it("unregisters one registration only, even of an equal surface", () => {
    const registry = createForegroundRegistry();
    const terminal = target("terminal");
    const off = registry.register(terminal);
    registry.register(terminal);
    off();
    off();
    expect(registry.resolve()).toBe(terminal);
  });
});
