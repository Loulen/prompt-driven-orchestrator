import { describe, expect, it } from "vitest";
import { listing, powers, version } from "../testing";
import {
  changingOf,
  confirmationFor,
  powersBeyond,
  isRollBack,
  newestCompatible,
  publishedDay,
  sizeLabel,
  updatesAvailable,
  versionNumbers,
  visibleListings,
  whyNotInstallable,
} from "./listing";

const incompatible = version({
  version: "1.0.0",
  compatible: false,
  incompatibility: {
    kind: "platform",
    short: "No build for this platform",
    reason: "no executable for this platform",
  },
});

describe("the Marketplace's listings", () => {
  it("picks the newest version this instance can install", () => {
    const l = listing({
      id: "demo",
      versions: [incompatible, version({ version: "0.9.0" })],
    });
    expect(newestCompatible(l)?.version).toBe("0.9.0");
    expect(whyNotInstallable(l)).toBeNull();
  });

  it("says why nothing can be installed", () => {
    const l = listing({ id: "demo", versions: [incompatible] });
    expect(whyNotInstallable(l)?.short).toBe("No build for this platform");
  });

  it("counts the installed extensions that have an update", () => {
    const list = [
      listing({
        id: "a",
        installed: {
          version: "0.1.0",
          state: "running",
          update_available: "0.2.0",
        },
      }),
      listing({ id: "b", installed: { version: "0.2.0", state: "running" } }),
      listing({ id: "c" }),
    ];
    expect(updatesAvailable(list)).toBe(1);
    expect(updatesAvailable(null)).toBe(0);
  });

  it("filters by tab and by search over name, description and Source", () => {
    const list = [
      listing({
        id: "alpha",
        installed: { version: "0.2.0", state: "running" },
      }),
      listing({
        id: "beta",
        description: "Mirrors merge requests",
        source: "other/repo",
      }),
    ];
    expect(visibleListings(list, "installed", "").map((l) => l.id)).toEqual([
      "alpha",
    ]);
    expect(visibleListings(list, "discover", "MERGE").map((l) => l.id)).toEqual(
      ["beta"],
    );
    expect(
      visibleListings(list, "discover", "other/").map((l) => l.id),
    ).toEqual(["beta"]);
    expect(visibleListings(list, "discover", "zzz")).toEqual([]);
  });

  it("shows a publication as its day", () => {
    expect(publishedDay("2026-12-03T10:00:00Z")).toBe("2026-12-03");
    expect(publishedDay(undefined)).toBeNull();
  });
});

describe("changing the version of an installed extension", () => {
  const installed = (over: object = {}) =>
    listing({
      id: "demo",
      installed: {
        version: "1.2.0",
        state: "running",
        powers: version({ version: "1.2.0" }).powers,
        ...over,
      },
      versions: [
        version({ version: "1.3.0" }),
        version({ version: "1.2.0" }),
        version({ version: "1.1.4" }),
      ],
    });

  it("reads versions as numbers and tells a roll back", () => {
    expect(versionNumbers("1.2")).toEqual([1, 2, 0]);
    expect(versionNumbers("1.2.3-beta.1")).toEqual([1, 2, 3]);
    expect(versionNumbers("nightly")).toBeNull();
    expect(isRollBack("1.2.0", "1.1.4")).toBe(true);
    expect(isRollBack("1.2.0", "1.10.0")).toBe(false);
    expect(isRollBack("1.2.0", "1.2.0")).toBe(false);
    expect(isRollBack("1.2.0", "nightly")).toBe(false);
  });

  it("asks nothing for an update of an ordinary extension", () => {
    expect(confirmationFor(installed(), "1.3.0")).toBeNull();
    expect(confirmationFor(listing({ id: "demo" }), "1.3.0")).toBeNull();
  });

  it("names what may not read when it goes back", () => {
    expect(confirmationFor(installed(), "1.1.4")).toEqual({
      title: "Roll back Demo?",
      consequence: "Content written by 1.2.0 may not read in 1.1.4.",
      lines: [],
      target: "1.2.0 → 1.1.4",
      action: "Roll back",
    });
  });

  it("always asks for an extension that answers authorization or identity", () => {
    expect(
      confirmationFor(installed({ answers_rights: true }), "1.3.0")
        ?.consequence,
    ).toBe("Requests are refused during the swap.");
    expect(
      confirmationFor(installed({ answers_rights: true }), "1.1.4")?.lines,
    ).toHaveLength(2);
  });

  it("asks before a version that does more, naming only what it adds", () => {
    const more = installed({});
    more.versions[0] = version({
      version: "1.3.0",
      powers: powers([
        {
          group: "rights",
          label: "Decides who may do what in every Projet",
          origin: "authorize",
        },
        ...version({ version: "1.3.0" }).powers.lines,
      ]),
    });
    expect(confirmationFor(more, "1.3.0")).toEqual({
      title: "Update Demo?",
      consequence: "1.3.0 does more than 1.2.0:",
      lines: ["Decides who may do what in every Projet (authorize)"],
      target: "1.2.0 → 1.3.0",
      action: "Update",
    });
  });

  it("compares with what the running version declared", () => {
    const before = powers([
      {
        group: "rights",
        label: "Receives every hook",
        origin: "no hook declared",
      },
    ]);
    const after = powers([
      {
        group: "rights",
        label: "Decides who may do what in every Projet",
        origin: "authorize",
      },
      { group: "adds", label: "Adds commands to pdo ext", origin: "cli" },
    ]);
    expect(powersBeyond(after, before).map((line) => line.origin)).toEqual([
      "cli",
    ]);
    expect(powersBeyond(after, undefined)).toHaveLength(2);
    expect(powersBeyond(before, before)).toEqual([]);
    const env = (origin: string) =>
      powers([
        {
          group: "does",
          label: "Adds environment variables to agents and scripts it launches",
          origin,
        },
      ]);
    expect(
      powersBeyond(env("node_env, session_env"), env("node_env")),
    ).toHaveLength(1);
    expect(
      powersBeyond(env("node_env, session_env"), env("session_env, node_env")),
    ).toEqual([]);
  });

  it("takes the daemon's word for a change in flight, else the one this window asked", () => {
    const updating = installed({
      updating: { version: "1.3.0", phase: "starting" },
    });
    expect(changingOf(updating, undefined)).toEqual({
      version: "1.3.0",
      phase: "starting",
    });
    expect(changingOf(installed(), "1.3.0")).toEqual({
      version: "1.3.0",
      phase: "downloading",
    });
    expect(changingOf(installed(), undefined)).toBeNull();
  });

  it("writes what a folder weighs", () => {
    expect([
      sizeLabel(12),
      sizeLabel(2048),
      sizeLabel(3 * 1024 * 1024),
    ]).toEqual(["12 B", "2 KB", "3.0 MB"]);
  });
});
