import { defineConfig, devices } from "@playwright/test";

// The journeys (e2e/journeys): what a person does from one end to the other, on the real daemon
// with a fake `claude` that does the work its prompt asks (e2e/world). And what only a browser can
// see, a size, a scroll, a key (e2e/browser-only). Each test has a daemon,
// a home, a port and a tmux server of its own, so they run side by side and may stop their daemon.
// The other browser tests share one daemon: playwright.config.ts.
export default defineConfig({
  testDir: "./e2e",
  testMatch: ["journeys/**/*.spec.ts", "browser-only/**/*.spec.ts"],
  globalSetup: "./e2e/world/build.ts",
  fullyParallel: true,
  workers: process.env.CI ? 4 : 1,
  forbidOnly: !!process.env.CI,
  // No second try: a journey that fails now and then is a bug, its own or PDO's.
  retries: 0,
  timeout: 60_000,
  // An agent starts, works and ends within an expectation: a loaded machine needs more than 5 s.
  expect: { timeout: 10_000 },
  reporter: process.env.CI ? [["list"], ["github"]] : "list",
  use: { ...devices["Desktop Chrome"], actionTimeout: 10_000, trace: "retain-on-failure" },
});
