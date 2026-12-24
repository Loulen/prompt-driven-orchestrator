import fs from "node:fs";

import { pipelineDocument } from "../world/pipeline";
import { act, expect, test } from "../world/test";

// A browser that never opened PDO: the welcome window is offered.
test.use({ storageState: { cookies: [], origins: [] } });

test("first start: a repository, a first Run, its result", async ({ page, world }) => {
  const shop = world.repository("shop", { "greeting.txt": "hello\n", "README.md": "# Shop\n" });
  const polish = pipelineDocument("polish", {
    nodes: {
      Writer: {
        out: ["report"],
        prompt: act(
          "Make the greeting nicer.",
          `
say $(input task)
echo 'Hello, dear customer!' > greeting.txt
run cat greeting.txt
gate finish
output report '# Greeting

It is **nicer** now.

\`\`\`mermaid
flowchart LR
  before --> after
\`\`\`'
run pdo complete`,
        ),
      },
    },
    wires: ["start -> Writer.task", "Writer.report -> end"],
  });
  const list = page.getByRole("complementary").first();
  const canvas = page.getByRole("application");
  const panel = page.getByRole("complementary").last();
  const form = page.getByRole("dialog", { name: "New Run" });
  const report = page.getByRole("dialog", { name: "report" });

  await test.step("the welcome window offers the tours, and « Later » is heard for good", async () => {
    await page.goto("/");
    const welcome = page.getByRole("dialog", { name: "Welcome to PDO" });
    await expect(welcome).toMatchAriaSnapshot(`
      - dialog "Welcome to PDO":
        - button /^Full tour 3 tours/
        - button /^Overview/
        - button /^First run/
        - button /^First pipeline/
        - button "Later"
    `);
    await welcome.getByRole("button", { name: "Later" }).click();
    await expect(welcome).toBeHidden();
    await page.reload();
    await expect(list.getByRole("status")).toHaveText(/No runs/);
    await expect(welcome).toBeHidden();
  });

  await test.step("a colleague's pipeline, imported from its file", async () => {
    await list.getByRole("tab", { name: "Pipelines" }).click();
    await expect(list.getByRole("status")).toHaveText(/No pipelines/);
    await list.getByRole("button", { name: "Import a workflow" }).click();
    const window = page.getByRole("dialog", { name: "Import a pipeline" });
    await window.locator("input[type=file]").setInputFiles({ name: "polish.yaml", mimeType: "text/yaml", buffer: Buffer.from(polish) });
    await window.getByRole("button", { name: "Import" }).click();
    await expect(window).toBeHidden();
    await expect(page.getByRole("tab", { name: /^polish/, selected: true })).toBeVisible();
    await expect(canvas.getByRole("group").filter({ hasText: "Writer" })).toBeVisible();
  });

  await test.step("the form: a repository picked in the explorer, a name, a prompt, a file", async () => {
    await page.getByRole("banner").getByRole("button", { name: "New run" }).click();
    await form.getByRole("button", { name: "Browse folders" }).click();
    const folders = page.getByRole("dialog", { name: "Choose a folder" });
    await folders.getByRole("button", { name: "shop" }).click();
    await expect(folders.getByTitle(shop.dir)).toBeVisible();
    await folders.getByRole("button", { name: "Select this folder" }).click();
    await expect(folders).toBeHidden();
    // Nobody has validated this pipeline yet: the form offers it apart.
    await form.getByRole("button", { name: "Pipeline", exact: true }).click();
    await page.getByRole("menuitem", { name: "Show test pipelines" }).click();
    await page.getByRole("menuitem", { name: /^polish/ }).click();
    await form.getByRole("checkbox", { name: "Auto" }).uncheck();
    await form.getByRole("textbox", { name: "Name" }).fill("Nicer greeting");
    await form.locator("input[type=file]").setInputFiles({ name: "tone.txt", mimeType: "text/plain", buffer: Buffer.from("warm") });
    await expect(form).toMatchAriaSnapshot(`
      - textbox "Name": Nicer greeting
      - checkbox "Auto"
      - textbox "Target repository": ${shop.dir}
      - img "Valid git repository"
      - button "Source branch": main local
      - button "Pipeline": polish 3n
      - combobox "Sandbox":
        - option "Default (off)" [selected]
      - button "Agent — New Run": Inherit claude · — · —
      - textbox "Prompt"
      - text: Files tone.txt 4 B
      - button "Remove tone.txt"
      - text: 1 file · 4 B / 50.0 MB
      - contentinfo:
        - text: 3 nodes · claude · shop@main
        - button "Run Ctrl ↵" [disabled]
    `);
    await form.getByRole("textbox", { name: "Prompt" }).fill("Greet the customer by name.");
    await form.getByRole("textbox", { name: "Prompt" }).press("Control+Enter");
    await expect(form).toBeHidden();
  });

  await test.step("the Run opens on its first node, at work in a live terminal", async () => {
    await expect(page.getByRole("tab", { name: /^Running Nicer greeting/, selected: true })).toBeVisible();
    await list.getByRole("tab", { name: "Runs" }).click();
    await expect(list.getByRole("button", { name: "Nicer greeting, Running" })).toBeVisible();
    await expect(panel.locator(".xterm-rows")).toContainText("Hello, dear customer!");
    await expect(canvas).toMatchAriaSnapshot(`
      - application:
        - /children: equal
        - img:
          - group "Edge from start to Writer"
        - img:
          - group "Edge from Writer to end"
        - group: Start
        - group:
          - img "Agent"
          - text: Writer
          - img "Running"
          - text: /^\\d+s ~\\$0\\.2000$/
        - group: End
        - img
        - text: /^\\d+%$/
    `);
    await expect(panel).toMatchAriaSnapshot(`
      - text: Running
      - heading "Writer" [level=2]
      - img "claude · frozen at spawn"
      - text: Iteration 1
      - tablist "Session view":
        - tab "Terminal" [selected]
        - tab "Conversation"
      - text: attached · live
      - button "Approve" [disabled]
      - tabpanel:
        - button "Outputs 1" [expanded]
        - text: report markdown missing
        - button "Inputs 1" [expanded]
        - button "Open task": task
        - text: _input/output.md 31 B
        - link "tone.txt 4 B"
        - term: Agent
        - definition: claude
        - term: Worktree
        - definition: run
    `);
    await panel.getByRole("tab", { name: "Conversation" }).click();
    await expect(panel).toMatchAriaSnapshot(`
      - button "Instructions PDO gave the agent"
      - article:
        - paragraph: Greet the customer by name.
      - button "Bash · cat greeting.txt"
      - textbox "Reply to the agent"
    `);
  });

  await test.step("it completes by itself: the whole screen follows, with no reload", async () => {
    world.openGate("finish");
    await expect(list.getByRole("button", { name: "Nicer greeting, Completed" })).toBeVisible();
    await expect(page.getByRole("tab", { name: /^Completed Nicer greeting/ })).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - text: Writer
        - img "Completed"
      - group:
        - text: End
        - img "Reached"
    `);
    await expect(panel).toMatchAriaSnapshot(`
      - text: Completed
      - heading "Writer" [level=2]
      - tabpanel:
        - button "Open report": report
        - text: Writer/iter-1/report/output.md 81 B written
    `);
  });

  await test.step("what it handed over, read then downloaded", async () => {
    await panel.getByRole("button", { name: "Open report" }).first().click();
    await expect(report).toMatchAriaSnapshot(`
      - heading "Greeting" [level=1]
      - paragraph:
        - text: It is
        - strong: nicer
        - text: now.
      - document:
        - paragraph: before
        - paragraph: after
    `);
    const [download] = await Promise.all([page.waitForEvent("download"), report.getByRole("link", { name: "Download" }).click()]);
    expect(fs.readFileSync(await download.path(), "utf8")).toMatch(/^# Greeting\n\nIt is \*\*nicer\*\* now\./);
    await page.keyboard.press("Escape");
    await expect(report).toBeHidden();
    await canvas.getByText("Start").click();
    await expect(panel).toMatchAriaSnapshot(`
      - text: Run start start runtime
      - button "Input" [expanded]
      - text: Greet the customer by name.
      - button "Files 1" [expanded]
      - link "tone.txt"
    `);
  });

  await test.step("what it changed, and what it cost", async () => {
    await page.locator(".react-flow__pane").click({ position: { x: 300, y: 600 } });
    await expect(panel).toMatchAriaSnapshot(`
      - text: /^polish \\w+ launched v1/
      - term: Repo
      - definition: ${shop.dir}
      - term: Source
      - definition: main 1↑ 0↓
      - text: /^Duration \\d+s Changes$/
      - button "+1 −1 · 1 file"
      - text: Est. cost ~$0.4000
    `);
    await panel.getByRole("button", { name: "+1 −1 · 1 file" }).click();
    await expect(panel).toMatchAriaSnapshot(`
      - tablist:
        - tab "Diff" [selected]
      - text: /^\\+1 −1 1 file \\w+ → \\w+$/
      - button "greeting.txt +1 −1 M" [expanded]
      - table:
        - rowgroup:
          - row /@@ -1,1 \\+1,1 @@/
          - row "hello"
          - row "Hello, dear customer!"
    `);
    // One's own checkout did not move.
    expect(shop.git("branch", "--show-current")).toBe("main");
    expect(fs.readFileSync(`${shop.dir}/greeting.txt`, "utf8")).toBe("hello\n");
  });
});
