import { describe, expect, it } from "vitest";
import { runRepositoriesOf } from "./runRepositories";

const others = (...paths: string[]) => paths.map((path) => ({ path }));

describe("runRepositoriesOf (CORE-760)", () => {
  it("lists the main repository first, then the others in the form's order", () => {
    expect(runRepositoriesOf(false, "/code/main", others("/code/z", "/code/a"))).toEqual([
      "/code/main",
      "/code/z",
      "/code/a",
    ]);
  });

  it("trims, leaves a blank row out and lists each path once", () => {
    expect(
      runRepositoriesOf(false, " /code/main ", others("", "/code/a ", "  ", "/code/main", " /code/a")),
    ).toEqual(["/code/main", "/code/a"]);
  });

  it("lists none for a Run without repository, whatever the form still holds", () => {
    expect(runRepositoriesOf(true, "/code/main", others("/code/a"))).toEqual([]);
  });

  it("lists the others alone while the main repository is blank", () => {
    expect(runRepositoriesOf(false, " ", others("/code/a"))).toEqual(["/code/a"]);
    expect(runRepositoriesOf(false, "", [])).toEqual([]);
  });
});
