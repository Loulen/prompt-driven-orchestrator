import { expect, it } from "vitest";

import config from "../playwright.config";

// CORE-671: on a pull request, Playwright's default captures the diff for its
// report with `git fetch origin <base> --depth=1`, which makes the clone shallow
// under the Runs the specs create.
it("never lets Playwright fetch the pull request's base into the clone", () => {
  expect(config.captureGitInfo?.diff).toBe(false);
});
