import { describe, expect, it } from "vitest";
import {
  isPreparing,
  preparationFailureDetail,
  preparationFailureLine,
  preparationFailureTitle,
  preparationLine,
  preparationText,
  preparationTitle,
  repoLabel,
} from "./runPreparation";

const cloning = { runner: "8f1c", runner_name: "box-1", phase: "cloning" as const };

describe("the words of a Run en préparation", () => {
  it("is the status preparing alone", () => {
    expect(isPreparing("preparing")).toBe(true);
    expect(isPreparing("waiting_for_runner")).toBe(false);
    expect(isPreparing(undefined)).toBe(false);
  });

  it("says its Runner and its phase on its row", () => {
    expect(preparationLine(cloning)).toBe("Preparing on box-1 · cloning…");
    expect(preparationLine({ ...cloning, phase: "provisioning" })).toBe("Preparing on box-1 · provisioning…");
    expect(preparationLine(undefined)).toBe("Preparing");
  });

  it("names the repository it clones in its banner, not the one it provisions", () => {
    expect(preparationTitle(cloning, "/src/acme/api.git")).toBe("Preparing on box-1 · cloning api…");
    expect(preparationTitle(cloning, null)).toBe("Preparing on box-1 · cloning…");
    expect(preparationTitle({ ...cloning, phase: "provisioning" }, "/src/acme/api")).toBe(
      "Preparing on box-1 · provisioning…",
    );
  });

  it("never says a Run without a repository is cloned: its Runner makes its folder", () => {
    const folder = { ...cloning, no_repo: true };
    expect(preparationLine(folder)).toBe("Preparing on box-1 · making its folder…");
    expect(preparationTitle(folder, null)).toBe("Preparing on box-1 · making its folder…");
    expect(preparationText(folder)).toContain("when its folder is ready");
    expect(preparationText(cloning)).toContain("when the repository is ready");
  });

  it("reads the last segment of a path or a URL as the repository", () => {
    expect(repoLabel("https://git.example.com/acme/api.git")).toBe("api");
    expect(repoLabel("C:\\src\\api")).toBe("api");
    expect(repoLabel("")).toBeNull();
  });
});

describe("the words of an Échec de préparation", () => {
  const failure = { ...cloning, cause: "no token for git.example.com", remedy: "Add one, then start again." };

  it("titles the phase that failed and its Runner", () => {
    expect(preparationFailureTitle(failure)).toBe("Clone failed on box-1");
    expect(preparationFailureTitle({ ...failure, phase: "provisioning" })).toBe("Provisioning failed on box-1");
    expect(preparationFailureTitle({ ...failure, no_repo: true })).toBe("Preparation failed on box-1");
  });

  it("says the cause, then the remedy when there is one", () => {
    expect(preparationFailureDetail(failure)).toBe(
      "Cause: no token for git.example.com\nRemedy: Add one, then start again.",
    );
    expect(preparationFailureDetail({ ...failure, remedy: undefined })).toBe("Cause: no token for git.example.com");
  });

  it("says on a Failed row which step failed and why", () => {
    const failure = { runner: "8f1c", runner_name: "box-1", phase: "cloning" as const, cause: "no token for git.example.com" };
    expect(preparationFailureLine(failure)).toBe("failed · clone failed: no token for git.example.com");
    expect(preparationFailureLine({ ...failure, no_repo: true, cause: "disk full" })).toBe(
      "failed · preparation failed: disk full",
    );
    expect(preparationFailureLine({ ...failure, phase: "provisioning", cause: "disk full" })).toBe(
      "failed · provisioning failed: disk full",
    );
  });
});
