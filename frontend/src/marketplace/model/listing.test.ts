import { describe, expect, it } from "vitest";
import { listing, version } from "../testing";
import { newestCompatible, publishedDay, updatesAvailable, visibleListings, whyNotInstallable } from "./listing";

const incompatible = version({
  version: "1.0.0",
  compatible: false,
  incompatibility: { kind: "platform", short: "No build for this platform", reason: "no executable for this platform" },
});

describe("the Marketplace's listings", () => {
  it("picks the newest version this instance can install", () => {
    const l = listing({ id: "demo", versions: [incompatible, version({ version: "0.9.0" })] });
    expect(newestCompatible(l)?.version).toBe("0.9.0");
    expect(whyNotInstallable(l)).toBeNull();
  });

  it("says why nothing can be installed", () => {
    const l = listing({ id: "demo", versions: [incompatible] });
    expect(whyNotInstallable(l)?.short).toBe("No build for this platform");
  });

  it("counts the installed extensions that have an update", () => {
    const list = [
      listing({ id: "a", installed: { version: "0.1.0", state: "running", update_available: "0.2.0" } }),
      listing({ id: "b", installed: { version: "0.2.0", state: "running" } }),
      listing({ id: "c" }),
    ];
    expect(updatesAvailable(list)).toBe(1);
    expect(updatesAvailable(null)).toBe(0);
  });

  it("filters by tab and by search over name, description and Source", () => {
    const list = [
      listing({ id: "alpha", installed: { version: "0.2.0", state: "running" } }),
      listing({ id: "beta", description: "Mirrors merge requests", source: "other/repo" }),
    ];
    expect(visibleListings(list, "installed", "").map((l) => l.id)).toEqual(["alpha"]);
    expect(visibleListings(list, "discover", "MERGE").map((l) => l.id)).toEqual(["beta"]);
    expect(visibleListings(list, "discover", "other/").map((l) => l.id)).toEqual(["beta"]);
    expect(visibleListings(list, "discover", "zzz")).toEqual([]);
  });

  it("shows a publication as its day", () => {
    expect(publishedDay("2026-12-03T10:00:00Z")).toBe("2026-12-03");
    expect(publishedDay(undefined)).toBeNull();
  });
});
