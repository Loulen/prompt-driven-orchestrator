import fs from "node:fs";

import { openNode } from "../world/canvas";
import { act, expect, test } from "../world/test";

test("a node fails: read why, retry, the Run finishes", async ({ page, world }) => {
  const shop = world.repository("shop", { "index.html": "<h1>Shop</h1>\n" });
  world.pipeline("release", {
    nodes: {
      Build: {
        out: ["log"],
        script: `#!/usr/bin/env bash
if [ ! -e LICENSE ]; then echo "LICENSE is missing" >&2; exit 1; fi
mkdir -p "$(dirname "$PDO_OUTPUT_LOG")" && echo "Built with its LICENSE" > "$PDO_OUTPUT_LOG"
`,
      },
      Publish: {
        in: ["log"],
        out: ["url"],
        prompt: act(
          "Publish the build.",
          `
say "I publish: $(input log)"
if [ -e "$HOME/gates/token" ]; then output url "https://shop.example"; run pdo complete
else run "pdo fail --reason 'The registry answers 401: no token.'"; fi`,
        ),
      },
    },
    wires: ["start -> Build.task", "Build.log -> Publish.log", "Publish.url -> end"],
  });
  const run = /Run (\S+)/.exec(world.pdo("run", "create", "release", "-i", "Release it.", "--target-repo", shop.dir, "--name", "Release 1.0"))![1];
  const list = page.getByRole("complementary").first();
  const canvas = page.getByRole("application");
  const panel = page.getByRole("complementary").last();

  await test.step("the list says that the Run needs someone, and why", async () => {
    await page.goto("/");
    await expect(list.getByRole("button", { name: "Release 1.0, Awaiting you" })).toBeVisible();
    await expect(list.getByRole("img", { name: /Build failed .*: script exited 1$/ })).toBeVisible();
  });

  await test.step("the Run opens on the failed node, with its last words", async () => {
    await list.getByRole("button", { name: "Release 1.0, Awaiting you" }).click();
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - img "Script"
        - text: Build
        - img "Failed"
      - group:
        - img "Agent"
        - text: Publish
        - img "Pending"
    `);
    await expect(panel).toMatchAriaSnapshot(`
      - text: Failed
      - heading "Build" [level=2]
      - text: Iteration 1
      - alert:
        - strong: Failed
        - text: — script exited 1
        - button "Retry"
      - button "Release 1.0 › Build ended"
      - button "Approve" [disabled]
      - tabpanel:
        - text: log markdown missing
    `);
    await panel.getByRole("button", { name: "Release 1.0 › Build ended" }).click();
    await expect(panel.locator(".xterm-rows")).toContainText("LICENSE is missing");
  });

  await test.step("the cause fixed, Retry plays the node again and the next one starts", async () => {
    fs.writeFileSync(`${shop.dir}/.pdo/runs/${run}/worktree/LICENSE`, "MIT\n");
    await panel.getByRole("alert").getByRole("button", { name: "Retry" }).click();
    await expect(panel).toMatchAriaSnapshot(`
      - text: Completed
      - heading "Build" [level=2]
      - text: Iteration 2
      - tabpanel:
        - button "Open log": log
        - text: Build/iter-2/log/output.md 23 B written
    `);
    await expect(panel.getByRole("alert")).toBeHidden();
    await expect(list.getByRole("img", { name: /Publish failed .*: The registry answers 401: no token\.$/ })).toBeVisible();
  });

  await test.step("an agent that gives up says why, and what it did before", async () => {
    await openNode(page, "Publish");
    await expect(panel).toMatchAriaSnapshot(`
      - text: Failed
      - heading "Publish" [level=2]
      - text: Iteration 1
      - alert:
        - strong: Failed
        - text: "— The registry answers 401: no token."
        - button "Retry"
    `);
    await panel.getByRole("tab", { name: "Conversation" }).click();
    await expect(panel).toMatchAriaSnapshot(`
      - button "Instructions PDO gave the agent"
      - article:
        - paragraph: "I publish: Built with its LICENSE"
      - 'button "Bash · pdo fail --reason ''The registry answers 401: no token.''"'
    `);
  });

  await test.step("retried, it finishes the Run", async () => {
    world.openGate("token");
    await panel.getByRole("alert").getByRole("button", { name: "Retry" }).click();
    await expect(list.getByRole("button", { name: "Release 1.0, Completed" })).toBeVisible();
    await expect(page.getByRole("tab", { name: /^Completed Release 1.0/ })).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - text: Build
        - img "Completed"
      - group:
        - text: Publish
        - img "Completed"
        - text: /^\\d+s ~\\$0\\.5000$/
      - group:
        - text: End
        - img "Reached"
    `);
    await expect(panel.getByRole("alert")).toBeHidden();
    await panel.getByRole("button", { name: "Open url" }).first().click();
    await expect(page.getByRole("dialog", { name: "url" }).getByText("https://shop.example")).toBeVisible();
    await page.keyboard.press("Escape");
  });

  await test.step("what was done before the second failure was not done again", async () => {
    await openNode(page, "Build");
    await expect(panel).toMatchAriaSnapshot(`
      - text: Completed
      - heading "Build" [level=2]
      - text: Iteration 2
    `);
  });
});
