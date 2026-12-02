import { describe, expect, it } from "vitest";
import { repoName } from "./diskHealth";

describe("repoName", () => {
  it("names a repository by the last segment of its path", () => {
    expect(repoName("/repos/demo-app")).toBe("demo-app");
    expect(repoName("/repos/app/")).toBe("app");
  });

  it("says a Run sans dépôt has no repository, never an empty label (CORE-383)", () => {
    expect(repoName("")).toBe("no repository");
  });
});
