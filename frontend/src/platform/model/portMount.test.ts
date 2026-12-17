import { describe, expect, it } from "vitest";
import { portEntryUrl, portFrameUrl, portOf } from "./portMount";

describe("a mount de port", () => {
  it("is told from a mount de répertoire by its port", () => {
    const base = { name: "a", run_id: null, node_id: null, created_at: "", guide: null, owner: null, project_id: null };
    expect(portOf({ ...base, port: 3000 })).toBe(3000);
    expect(portOf({ ...base, directory: "/srv/a" })).toBeNull();
  });

  it("is entered through PDO, at a path of the app when given", () => {
    expect(portEntryUrl("https://pdo.example.net/", "shop")).toBe("https://pdo.example.net/pages/shop/open");
    expect(portEntryUrl("", "shop", "/orders?id=3")).toBe("/pages/shop/open?to=%2Forders%3Fid%3D3");
  });

  it("takes a guide entry to its own origin, never another", () => {
    const origin = "https://shop.pages.example.net";
    expect(portFrameUrl("shop", origin, "/orders?id=3")).toBe(`${origin}/orders?id=3`);
    expect(portFrameUrl("shop", origin, "orders")).toBe(`${origin}/orders`);
    expect(portFrameUrl("shop", origin, "#notifs")).toBe(`${origin}/#notifs`);
    expect(portFrameUrl("shop", origin, "//evil.example/x")).toBe(`${origin}/x`);
    expect(portFrameUrl("shop", undefined, "/login")).toBe("/pages/shop/open?to=%2Flogin");
  });
});
