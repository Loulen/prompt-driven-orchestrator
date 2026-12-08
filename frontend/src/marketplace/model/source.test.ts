import { describe, expect, it } from "vitest";
import {
  canonicalSource,
  NOT_A_SOURCE,
  NOT_HTTPS,
  sourceForm,
  sourceLabel,
  sourceOrigin,
  sourcePath,
  sourceRefusal,
} from "./source";

describe("a Source as typed", () => {
  it("recognises a repository in the ways people copy it", () => {
    for (const input of ["acme/tools", " acme/tools/ ", "https://github.com/acme/tools", "github.com/acme/tools.git", "HTTPS://GitHub.com/acme/tools"]) {
      expect(sourceForm(input), input).toBe("repository");
      expect(canonicalSource(input), input).toBe("acme/tools");
    }
  });

  it("recognises the https address of an index", () => {
    const address = "https://mirror.example.org/pdo/index.json";
    expect(sourceForm(address)).toBe("address");
    expect(canonicalSource(address)).toBe(address);
    expect(sourceRefusal(address)).toBeNull();
  });

  it("refuses http with its own sentence, and anything else with what is accepted", () => {
    expect(sourceRefusal("http://mirror.example.org/index.json")).toBe(NOT_HTTPS);
    for (const input of ["acme", "a/b/c", "a b/c", "ftp://x.org/i.json", "https://u:p@x.org/i.json", "https://", "https://github.com/acme", "https://github.com/acme/tools/tree/main"]) {
      expect(sourceRefusal(input), input).toBe(NOT_A_SOURCE);
    }
    expect(sourceForm("")).toBe("empty");
    // The one http read: to this machine.
    expect(sourceForm("http://127.0.0.1:8080/index.json")).toBe("address");
    expect(sourceForm("http://localhost/index.json")).toBe("address");
    expect(sourceForm("http://127.0.0.2/index.json")).toBe("address");
    expect(sourceRefusal("http://192.168.1.4/index.json")).toBe(NOT_HTTPS);
    expect(sourceRefusal("")).toBeNull();
  });
});

describe("a Source as shown", () => {
  it("drops https:// from an address and leaves a repository alone", () => {
    expect(sourceLabel("https://mirror.example.org/pdo/index.json")).toBe("mirror.example.org/pdo/index.json");
    expect(sourceLabel("acme/tools")).toBe("acme/tools");
  });

  it("names the origin: the host of an address, the owner side of a repository", () => {
    expect(sourceOrigin("https://mirror.example.org/pdo/index.json")).toBe("mirror.example.org");
    expect(sourceOrigin("acme/tools")).toBe("tools");
  });

  it("encodes the whole Source as one path segment", () => {
    expect(sourcePath("https://mirror.example.org/pdo/index.json")).toBe("https%3A%2F%2Fmirror.example.org%2Fpdo%2Findex.json");
    expect(sourcePath("acme/tools")).toBe("acme%2Ftools");
  });
});
