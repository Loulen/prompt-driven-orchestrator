import { describe, expect, it } from "vitest";
import {
  formatDeepLink,
  followDeepLink,
  formatNodeLink,
  formatPipelineLink,
  formatPipelineNameLink,
  formatRunLink,
  formatStatsTabLink,
  isDeepLink,
  isPipelineLink,
  isRunLink,
  parseDeepLink,
  parsePipelineLink,
  parsePipelineNameLink,
  parseRunLink,
  registerPageHost,
  parseRunTarget,
  parseStatsTabLink,
} from "./deepLink";
import { extensionUiModule } from "./uiModule";

describe("a deep link", () => {
  it("names the extension, its page location and the path", () => {
    expect(parseDeepLink("#/ext/demo/topbar/end/folder/drafts")).toEqual({
      extension: "demo",
      location: "topbar/end",
      path: "folder/drafts",
    });
    expect(parseDeepLink("http://localhost:6280/#/ext/test/topbar/start")).toEqual({
      extension: "test",
      location: "topbar/start",
      path: "",
    });
  });

  it("names no location when what follows the id is not a page location", () => {
    expect(parseDeepLink("#/ext/audit/journal")).toEqual({ extension: "audit", location: null, path: "journal" });
    expect(parseDeepLink("#/ext/demo/topbar/endless")).toEqual({
      extension: "demo",
      location: null,
      path: "topbar/endless",
    });
    expect(parseDeepLink("#/runs")).toBeNull();
    expect(parseDeepLink("#/ext/")).toBeNull();
  });

  it("round-trips through its written form", () => {
    const link = formatDeepLink("demo", "topbar/end", "/page/Doc é");
    expect(link).toBe("#/ext/demo/topbar/end/page/Doc%20%C3%A9");
    expect(parseDeepLink(link)?.path).toBe("page/Doc é");
    expect(isDeepLink(link)).toBe(true);
    expect(isDeepLink("/#/ext/demo/topbar/end")).toBe(true);
    expect(isDeepLink("https://example.com/#/ext/demo")).toBe(false);
  });
});

describe("a link toward an extension's Stats tab", () => {
  it("names the extension and the path handed to its tab", () => {
    expect(parseStatsTabLink("#/ext/demo/stats/tab/foo/bar")).toEqual({ extension: "demo", path: "foo/bar" });
    expect(parseStatsTabLink("http://localhost:6280/#/ext/demo/stats/tab")).toEqual({ extension: "demo", path: "" });
    expect(parseStatsTabLink("/#/ext/demo/stats/tab/")).toEqual({ extension: "demo", path: "" });
  });

  it("is no link toward a page, and a page's link is no Stats tab", () => {
    expect(parseDeepLink("#/ext/demo/stats/tab/foo")?.location).toBeNull();
    expect(parseStatsTabLink("#/ext/demo/topbar/end/stats/tab")).toBeNull();
    expect(parseStatsTabLink("#/ext/demo/stats/tabs/foo")).toBeNull();
    expect(parseStatsTabLink("#/ext/demo")).toBeNull();
    expect(parseStatsTabLink("#/runs/r1")).toBeNull();
  });

  it("round-trips through its written form, and is followed as a deep link", () => {
    const link = formatStatsTabLink("demo", "/delivery pipeline");
    expect(link).toBe("#/ext/demo/stats/tab/delivery%20pipeline");
    expect(parseStatsTabLink(link)).toEqual({ extension: "demo", path: "delivery pipeline" });
    expect(formatStatsTabLink("demo")).toBe("#/ext/demo/stats/tab");
    expect(isDeepLink(link)).toBe(true);
  });
});

describe("a link toward a Run", () => {
  it("names the Run, however it is written", () => {
    expect(parseRunLink("#/runs/20261005-171614-2fb5c1b")).toBe("20261005-171614-2fb5c1b");
    expect(parseRunLink("http://localhost:5272/#/runs/r1/")).toBe("r1");
    expect(parseRunLink(formatRunLink("a b/c"))).toBeNull();
    expect(parseRunLink(formatRunLink("a b"))).toBe("a b");
    expect(parseRunLink("#/runs/")).toBeNull();
    expect(parseRunLink("#/runs/r1/review")).toBeNull();
    expect(parseRunLink("#/ext/demo/topbar/end")).toBeNull();
  });

  it("may name a node of the Run, or an artifact of that node", () => {
    expect(parseRunTarget("#/runs/r1")).toEqual({ runId: "r1", nodeId: null, iter: null });
    expect(parseRunTarget("#/runs/r1/nodes/design")).toEqual({ runId: "r1", nodeId: "design", iter: null });
    expect(parseRunTarget("https://pdo.example.net/#/runs/r1/nodes/design/artifacts/out")).toEqual({
      runId: "r1",
      nodeId: "design",
      iter: null,
    });
    expect(parseRunLink("#/runs/r1/nodes/design")).toBe("r1");
    expect(parseRunTarget("#/runs/r1/nodes")).toBeNull();
    expect(parseRunTarget("#/runs/r1/nodes/design/artifacts")).toBeNull();
    expect(parseRunTarget("#/runs/r1//design")).toBeNull();
  });

  it("may name the iteration of the node", () => {
    expect(parseRunTarget("#/runs/r1/nodes/design/iter/2")).toEqual({ runId: "r1", nodeId: "design", iter: 2 });
    expect(parseRunLink("#/runs/r1/nodes/design/iter/2")).toBe("r1");
    expect(parseRunTarget("#/runs/r1/nodes/design/iter/0")).toBeNull();
    expect(parseRunTarget("#/runs/r1/nodes/design/iter/two")).toBeNull();
    expect(parseRunTarget("#/runs/r1/nodes/design/iter")).toBeNull();
  });

  it("toward a node is handed to the extensions by the shared module", () => {
    expect(extensionUiModule.nodeLink).toBe(formatNodeLink);
    expect(extensionUiModule.runLink).toBe(formatRunLink);
  });

  it("toward a node is written as the daemon writes it", () => {
    expect(formatNodeLink("r1", "design")).toBe("#/runs/r1/nodes/design");
    expect(formatNodeLink("r1", "design", 3)).toBe("#/runs/r1/nodes/design/iter/3");
    expect(formatNodeLink("r 1", "a/b")).toBe("#/runs/r%201/nodes/a%2Fb");
    expect(parseRunTarget(formatNodeLink("r 1", "x y", 2))).toEqual({ runId: "r 1", nodeId: "x y", iter: 2 });
  });

  it("is a link of its own, not an extension's", () => {
    expect(isRunLink("#/runs/r1")).toBe(true);
    expect(isRunLink("/#/runs/r1")).toBe(true);
    expect(isRunLink("#/ext/demo")).toBe(false);
    expect(isDeepLink("#/runs/r1")).toBe(false);
    expect(parseDeepLink("#/runs/r1")).toBeNull();
  });
});

describe("a link toward a Pipeline", () => {
  it("names the Pipeline, however it is written", () => {
    expect(parsePipelineNameLink("#/pipelines/delivery")).toBe("delivery");
    expect(parsePipelineNameLink("http://localhost:5272/#/pipelines/delivery/")).toBe("delivery");
    expect(parsePipelineNameLink("/#/pipelines/delivery")).toBe("delivery");
    expect(parsePipelineNameLink("#/pipelines/")).toBeNull();
    expect(parsePipelineNameLink("#/pipelines/a/b")).toBeNull();
    expect(parsePipelineNameLink("#/pipelines/%E0%A4%A")).toBeNull();
    expect(parsePipelineNameLink("#/runs/r1")).toBeNull();
  });

  it("percent-encodes the name: spaces, slashes and accents round-trip", () => {
    expect(formatPipelineNameLink("delivery")).toBe("#/pipelines/delivery");
    expect(formatPipelineNameLink("plan & ship")).toBe("#/pipelines/plan%20%26%20ship");
    expect(formatPipelineNameLink("team/déploiement")).toBe("#/pipelines/team%2Fd%C3%A9ploiement");
    for (const name of ["plan & ship", "team/déploiement", "100% sûr", "a#b?c"]) {
      expect(parsePipelineNameLink(formatPipelineNameLink(name))).toBe(name);
    }
  });

  it("is a link of its own, handed to the extensions by the shared module", () => {
    expect(isPipelineLink("#/pipelines/delivery")).toBe(true);
    expect(isPipelineLink("/#/pipelines/delivery")).toBe(true);
    expect(isPipelineLink("#/runs/r1")).toBe(false);
    expect(isDeepLink("#/pipelines/delivery")).toBe(false);
    expect(isRunLink("#/pipelines/delivery")).toBe(false);
    expect(extensionUiModule.pipelineLink).toBe(formatPipelineNameLink);
  });

  it("by its name is one segment, the Sélection's address two: neither reads the other", () => {
    expect(parsePipelineLink("#/pipelines/delivery")).toBeNull();
    expect(parsePipelineNameLink("#/pipelines/instance/delivery")).toBeNull();
    expect(parsePipelineLink("#/pipelines/instance/delivery")).toEqual({ scope: "instance", id: "delivery" });
    expect(isPipelineLink(formatPipelineLink("instance", "delivery"))).toBe(true);
  });

  it("is followed in both shapes", () => {
    for (const hash of ["#/pipelines/delivery", "#/pipelines/instance/delivery"]) {
      const unregister = registerPageHost();
      followDeepLink(`/${hash}`);
      unregister();
      expect(window.location.hash).toBe(hash);
    }
  });
});

describe("a deep link toward a page of the Settings", () => {
  it("names the `settings/page` location, before the `settings` prefix", () => {
    expect(parseDeepLink("#/ext/test/settings/page/deep/inside")).toEqual({
      extension: "test",
      location: "settings/page",
      path: "deep/inside",
    });
    expect(parseDeepLink("#/ext/test/settings/page")?.location).toBe("settings/page");
    expect(parseDeepLink("#/ext/test/settings")?.location).toBeNull();
    expect(formatDeepLink("test", "settings/page", "a")).toBe("#/ext/test/settings/page/a");
  });
});
