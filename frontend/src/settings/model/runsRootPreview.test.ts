import { describe, expect, it } from "vitest";
import { PREVIEW_REPO_PLACEHOLDER, previewRepoName, runsRootPreview } from "./runsRootPreview";

describe("runsRootPreview (CORE-383)", () => {
  it("puts a Run under the root, in its repository's folder, and a Run without repository in work/", () => {
    expect(runsRootPreview("/mnt/fast/pdo-runs", "acogni-driver")).toEqual({
      repoRun: "/mnt/fast/pdo-runs/acogni-driver/<run id>/",
      noRepoRun: "/mnt/fast/pdo-runs/<run id>/work/",
    });
  });

  it("reads the root as the daemon stores it: trimmed, no trailing slash", () => {
    expect(runsRootPreview("  ~/runs/ ", "shop")).toEqual({
      repoRun: "~/runs/shop/<run id>/",
      noRepoRun: "~/runs/<run id>/work/",
    });
    expect(runsRootPreview("/", "shop").repoRun).toBe("/shop/<run id>/");
  });

  it("with no root, keeps a Run in its repository and a Run without repository under ~/.pdo/runs", () => {
    expect(runsRootPreview("", "shop")).toEqual({
      repoRun: "shop/.pdo/runs/<run id>/",
      noRepoRun: "~/.pdo/runs/<run id>/work/",
    });
    expect(runsRootPreview("   ", "shop").repoRun).toBe("shop/.pdo/runs/<run id>/");
  });
});

describe("previewRepoName", () => {
  it("names the first Projet's primary repository, else a member, else a placeholder", () => {
    expect(
      previewRepoName([
        { primary_repo: null, members: ["/code/a"] },
        { primary_repo: "/code/acogni-driver/", members: ["/code/acogni-driver"] },
      ]),
    ).toBe("acogni-driver");
    expect(previewRepoName([{ primary_repo: null, members: ["/code/shop"] }])).toBe("shop");
    expect(previewRepoName([])).toBe(PREVIEW_REPO_PLACEHOLDER);
  });
});
