import { defineConfig, devices } from "@playwright/test";

// The browser tests (layer 3b, ADR-0004), on the real daemon. Two projects, one command:
//  - `journeys`: what a person does from one end to the other, with a fake `claude` that does the
//    work its prompt asks (e2e/journeys), and what only a browser can see, a size, a scroll, a key
//    (e2e/browser-only). Each test has an instance of PDO of its own (e2e/world), which it may stop.
//  - `kept`: the others. Each worker keeps one instance from one file to the next (e2e/instance.ts),
//    so the tests of a file are played in turn.
// Either way there are as many instances alive as workers, never more.
export default defineConfig({
  testDir: "./e2e",
  globalSetup: "./e2e/world/build.ts",
  // Four on a CI machine, one here unless asked (--workers).
  workers: process.env.CI ? 4 : 1,
  forbidOnly: !!process.env.CI,
  // No second try: a test that fails now and then is a bug, its own or PDO's.
  retries: 0,
  reporter: process.env.CI ? [["list"], ["github"]] : "list",
  // CORE-671: on a pull request, Playwright would run `git fetch origin <base> --depth=1` in the
  // clone, to put the diff in its report. Neither reporter shows it.
  captureGitInfo: { diff: false },
  use: {
    ...devices["Desktop Chrome"],
    // The daemon compresses the interface anew for each browser, over 1 s of processor in a debug
    // build, for a page served on the same machine: ask for it as it is.
    extraHTTPHeaders: { "accept-encoding": "identity" },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [
    {
      name: "journeys",
      // Only the specs: `e2e/**/*.test.ts` are vitest unit tests of the harness.
      testMatch: ["journeys/**/*.spec.ts", "browser-only/**/*.spec.ts"],
      fullyParallel: true,
      timeout: 60_000,
      // An agent starts, works and ends within an expectation: a loaded machine needs more than 5 s.
      expect: { timeout: 10_000 },
      use: { actionTimeout: 10_000 },
    },
    {
      name: "kept",
      testMatch: "*.spec.ts",
      testIgnore: ["journeys/**", "browser-only/**"],
      fullyParallel: false,
      timeout: 30_000,
      expect: { timeout: 5_000 },
      // Recording a trace takes a third of the processor, and four workers use all of it in CI: a red
      // test leaves its message, its page and a picture there. Play it here for the trace.
      use: process.env.CI ? { trace: "off" } : {},
    },
  ],
});
