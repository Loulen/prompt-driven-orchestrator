import { describe, expect, it } from "vitest";
import { guidedAppPath, portEntryUrl, portFrameUrl, portOf } from "./portMount";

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
    expect(portFrameUrl("shop", origin, guidedAppPath("/orders?id=3"))).toBe(`${origin}/orders?id=3`);
    expect(portFrameUrl("shop", origin, guidedAppPath("orders"))).toBe(`${origin}/orders`);
    expect(portFrameUrl("shop", origin, guidedAppPath("#notifs"))).toBe(`${origin}/#notifs`);
    expect(portFrameUrl("shop", origin, guidedAppPath("//evil.example/x"))).toBe(`${origin}/x`);
    expect(portFrameUrl("shop", undefined, guidedAppPath("/login"))).toBe("/pages/shop/open?to=%2Flogin");
  });

  it("scrolls an anchor on the page the guide last led to", () => {
    expect(guidedAppPath("#notifs", "/demandes")).toBe("/demandes#notifs");
    expect(guidedAppPath("#b", "/demandes?x=1#a")).toBe("/demandes?x=1#b");
    expect(guidedAppPath("login", "/demandes")).toBe("/login");
  });
});
