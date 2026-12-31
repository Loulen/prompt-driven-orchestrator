import { describe, expect, it } from "vitest";
import { EXAMPLE_CHECK, guardScript } from "./guardScript";

describe("guardScript", () => {
  it("runs the guard's command and skips the Run when it fails", () => {
    expect(guardScript(" test -f go ")).toBe(
      [
        "#!/bin/bash",
        "# Nothing to do: the Run ends here, skipped.",
        "if ! out=$(test -f go); then",
        '  pdo skip --reason "Nothing to do"',
        "  exit 0",
        "fi",
        'echo "$out" > "$PDO_OUTPUT_OUT"',
      ].join("\n"),
    );
  });

  it("puts a command of several lines, or with a comment, on its own lines", () => {
    expect(guardScript("test -f go # wait\necho ok")).toContain("out=$(\ntest -f go # wait\necho ok\n); then");
    expect(guardScript("true # always")).toContain("out=$(\ntrue # always\n); then");
  });

  it("shows an example without a command", () => {
    expect(guardScript("  ")).toContain(`out=$(${EXAMPLE_CHECK}); then`);
  });
});
