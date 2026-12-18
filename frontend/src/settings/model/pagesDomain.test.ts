import { describe, expect, it } from "vitest";
import { exampleMountOrigin, isPagesDomain } from "./pagesDomain";

describe("the Pages domain", () => {
  it("is a domain only, as the daemon accepts it", () => {
    for (const ok of ["pages.example.net", "Pages.Example.NET.", "pages.localhost", "a-b.c1"]) {
      expect(isPagesDomain(ok), ok).toBe(true);
    }
    for (const bad of ["", "https://x", "pages.example.net:443", "pages.example.net/x", "-a.net", "a..net", "a_b.net"]) {
      expect(isPagesDomain(bad), bad).toBe(false);
    }
  });

  it("gives a mount the Public URL's scheme and port", () => {
    expect(exampleMountOrigin("https://pdo.example.net", "pages.pdo.example.net")).toBe(
      "https://my-app.pages.pdo.example.net",
    );
    expect(exampleMountOrigin("http://localhost:5272", "pages.localhost")).toBe("http://my-app.pages.localhost:5272");
  });
});
