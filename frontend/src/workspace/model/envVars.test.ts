import { describe, expect, it } from "vitest";
import {
  blankRow,
  envSummary,
  insertToken,
  mergeInherited,
  nameRefusal,
  overriddenNames,
  overrideRow,
  rowErrors,
  rowsOf,
  sameLayer,
  toDeclared,
  type EnvRow,
} from "./envVars";

function row(name: string, value = "v", extra: Partial<EnvRow> = {}): EnvRow {
  return { ...blankRow(), name, value, ...extra };
}

describe("the name rule (the daemon's)", () => {
  it("accepts a shell identifier", () => {
    for (const name of ["RUSTC_WRAPPER", "_x", "a1"]) expect(nameRefusal(name)).toBeNull();
  });

  it("refuses PATH, HOME and PDO_* with the daemon's wording", () => {
    expect(nameRefusal("PDO_NODE_ID")).toBe(
      "`PDO_NODE_ID` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared",
    );
    expect(nameRefusal("PATH")).toMatch(/reserved/);
    expect(nameRefusal("HOME")).toMatch(/reserved/);
    expect(nameRefusal("PDO")).toBeNull();
  });

  it("refuses what is not an identifier", () => {
    for (const name of ["1A", "A-B", "A B", ""]) expect(nameRefusal(name)).toMatch(/not a valid variable name/);
  });
});

describe("rowErrors", () => {
  it("flags a reserved name, a second declaration and a value without a name; ignores blank rows", () => {
    const rows = [row("A"), row("PDO_X"), row("A"), row("", "orphan"), blankRow()];
    const errors = rowErrors(rows);
    expect(errors.get(rows[0].key)).toBeUndefined();
    expect(errors.get(rows[1].key)).toMatch(/reserved/);
    expect(errors.get(rows[2].key)).toBe("`A` is declared twice");
    expect(errors.get(rows[3].key)).toBe("A variable needs a name");
    expect(errors.has(rows[4].key)).toBe(false);
  });
});

describe("secrets", () => {
  it("are never read back: a stored secret starts blank and, left blank, is re-sent with a null value", () => {
    const rows = rowsOf([
      { name: "GITHUB_TOKEN", value: null, secret: true },
      { name: "PLAIN", value: "x", secret: false },
    ]);
    expect(rows[0]).toMatchObject({ value: "", secret: true, stored: true });
    expect(toDeclared(rows)).toEqual([
      { name: "GITHUB_TOKEN", value: null, secret: true },
      { name: "PLAIN", value: "x", secret: false },
    ]);
  });

  it("a stored secret retyped sends its new value", () => {
    const [stored] = rowsOf([{ name: "T", value: null, secret: true }]);
    expect(toDeclared([{ ...stored, value: "new" }])).toEqual([{ name: "T", value: "new", secret: true }]);
  });

  it("a stored secret keeps its stored value whatever the eye toggled, and is never emptied by unmarking it", () => {
    const [stored] = rowsOf([{ name: "T", value: null, secret: true }]);
    const plain = { ...stored, secret: false };
    expect(plain.stored).toBe(true);
    expect(rowErrors([plain]).get(plain.key)).toBe("Type a value to unmark the secret");
    const back = { ...plain, secret: true };
    expect(rowErrors([back]).size).toBe(0);
    expect(toDeclared([back])).toEqual([{ name: "T", value: null, secret: true }]);
    const retyped = { ...plain, value: "now plain" };
    expect(rowErrors([retyped]).size).toBe(0);
    expect(toDeclared([retyped])).toEqual([{ name: "T", value: "now plain", secret: false }]);
  });

  it("refuses a secret with nothing typed nor stored: an override says to type or remove it", () => {
    const override = overrideRow({ name: "T", value: null, secret: true, layer: "project" });
    expect(rowErrors([override]).get(override.key)).toBe("Type a value or remove the override");
    expect(rowErrors([{ ...override, value: "tok" }]).size).toBe(0);
    const fresh = row("NEW", "", { secret: true });
    expect(rowErrors([fresh]).get(fresh.key)).toBe("Type the secret's value");
    expect(rowErrors([row("PLAIN", "")]).size).toBe(0);
  });

  it("an inherited secret overridden types its own value", () => {
    expect(overrideRow({ name: "T", value: null, secret: true, layer: "project" })).toMatchObject({
      name: "T",
      value: "",
      secret: true,
      stored: false,
    });
    expect(overrideRow({ name: "P", value: "x", secret: false, layer: "instance" })).toMatchObject({ value: "x" });
  });
});

describe("toDeclared / sameLayer", () => {
  it("drops blank rows and trims names", () => {
    expect(toDeclared([row(" A ", "1"), blankRow()])).toEqual([{ name: "A", value: "1", secret: false }]);
  });

  it("compares the rows with the layer as loaded", () => {
    const loaded = [{ name: "T", value: null, secret: true }];
    const rows = rowsOf(loaded);
    expect(sameLayer(rows, loaded)).toBe(true);
    expect(sameLayer([...rows, blankRow()], loaded)).toBe(true);
    expect(sameLayer([...rows, row("B")], loaded)).toBe(false);
  });
});

describe("mergeInherited", () => {
  it("lets a finer layer win by name, in the order names first appeared", () => {
    const merged = mergeInherited([
      { layer: "instance", vars: [{ name: "A", value: "i", secret: false }, { name: "B", value: "i", secret: false }] },
      { layer: "project", vars: [{ name: "A", value: "p", secret: false }, { name: "C", value: null, secret: true }] },
    ]);
    expect(merged).toEqual([
      { name: "A", value: "p", secret: false, layer: "project" },
      { name: "B", value: "i", secret: false, layer: "instance" },
      { name: "C", value: null, secret: true, layer: "project" },
    ]);
  });

  it("names what the edited layer overrides", () => {
    expect(overriddenNames([row(" A "), blankRow()])).toEqual(new Set(["A"]));
  });
});

describe("insertToken", () => {
  it("replaces the selection and puts the caret after the token", () => {
    expect(insertToken("/tmp/target", "{run_dir}", 0, 4)).toEqual({ value: "{run_dir}/target", caret: 9 });
  });

  it("appends without a known caret", () => {
    expect(insertToken("a", "{iter}", null, null)).toEqual({ value: "a{iter}", caret: 7 });
  });
});

describe("envSummary", () => {
  it("counts the inherited layers and the edited one", () => {
    const inherited = mergeInherited([
      { layer: "instance", vars: [{ name: "A", value: "", secret: false }] },
      { layer: "project", vars: [{ name: "B", value: "", secret: false }] },
    ]);
    expect(envSummary(inherited, [], "Run")).toBe("2 inherited (instance, project) · none set for this Run");
    expect(envSummary([], [row("X")], "Run")).toBe("nothing inherited · 1 set for this Run");
  });
});
