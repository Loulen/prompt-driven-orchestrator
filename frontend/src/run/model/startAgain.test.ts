import { describe, expect, it } from "vitest";
import { startAgainPrefill } from "./startAgain";

describe("Start again", () => {
  it("opens New Run on the Run's Projet, its repositories, the primary first, and its prompt", () => {
    expect(
      startAgainPrefill({
        project_id: "p1",
        target_repo: "/src/api",
        target_repos: [{ repo: "/src/lib", alias: "lib", sha: "abc" }],
        input: "Fix the login",
      }),
    ).toEqual({ project: "p1", repositories: ["/src/api", "/src/lib"], input: "Fix the login" });
  });

  it("leaves out what the Run did not have", () => {
    expect(startAgainPrefill({ target_repo: undefined, input: null })).toEqual({});
  });
});
