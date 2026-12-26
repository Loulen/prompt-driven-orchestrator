import fs from "node:fs";

import { openNode } from "../world/canvas";
import { act, expect, test } from "../world/test";

test("a Run is paused, resumed, archived, and its results are found again", async ({ page, world }) => {
  const shop = world.repository("shop", { "notes.txt": "" });
  world.pipeline("write-up", {
    nodes: {
      Draft: { out: ["draft"], prompt: act("Draft it.", `echo draft >> notes.txt\ngate draft\noutput draft "A first draft."\nrun pdo complete`) },
      Publish: {
        in: ["draft"],
        out: ["report"],
        // It says whether it was started before the Run was resumed.
        prompt: act(
          "Publish it.",
          `
[ -e "$HOME/gates/resumed" ] && when=after || when=before
echo publish >> notes.txt
output report "Published $when the resume, from: $(input draft)"
run pdo complete`,
        ),
      },
    },
    wires: ["start -> Draft.task", "Draft.draft -> Publish.draft", "Publish.report -> end"],
  });
  world.pdo("run", "create", "write-up", "-i", "Write it up.", "--target-repo", shop.dir, "--name", "Write-up");
  const list = page.getByRole("complementary").first();
  const canvas = page.getByRole("application");
  const panel = page.getByRole("complementary").last();
  const row = (status: string) => list.getByRole("button", { name: `Write-up, ${status}`, exact: true });
  const readReport = async () => {
    const report = page.getByRole("dialog", { name: "report" });
    await panel.getByRole("button", { name: "Open report" }).first().click();
    await expect(report.getByText("Published after the resume, from: A first draft.")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(report).toBeHidden();
  };
  const cards = (draft: string, publish: string) => `
    - group:
      - text: Draft
      - img "${draft}"
    - group:
      - text: Publish
      - img "${publish}"
  `;

  await test.step("a Run at work is paused from the list", async () => {
    await page.goto("/");
    await row("Running").click();
    await expect(panel.getByRole("heading", { name: "Draft" })).toBeVisible();
    await row("Running").getByRole("button", { name: "Pause" }).click();
    await expect(row("Paused")).toBeVisible();
    await expect(page.getByRole("tab", { name: /^Paused Write-up/ })).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(cards("Running", "Pending"));
  });

  await test.step("the agent at work ends its part, the next one waits", async () => {
    world.openGate("draft");
    await expect(canvas).toMatchAriaSnapshot(cards("Completed", "Pending"));
    await expect(panel.getByRole("button", { name: "Open draft" }).first()).toBeVisible();
    await expect(row("Paused")).toBeVisible();
  });

  await test.step("resumed, it goes on where it was", async () => {
    world.openGate("resumed");
    await row("Paused").getByRole("button", { name: "Resume" }).click();
    await expect(row("Completed")).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(cards("Completed", "Completed"));
    await openNode(page, "Publish");
    await readReport();
  });

  const archive = async () => {
    await row("Completed").hover();
    await list.getByRole("button", { name: "More actions for Write-up" }).click();
    await page.getByRole("menuitem", { name: "Cleanup" }).click();
  };
  await test.step("archived while its work is nowhere else, it would lose it: PDO says so", async () => {
    await archive();
    const loses = page.getByRole("dialog", { name: "Archive this run and lose its work?" });
    await expect(loses).toMatchAriaSnapshot(`
      - paragraph: Loses 2 commits
      - group:
        - paragraph: "No other branch keeps this work. Archiving deletes it:"
        - paragraph: not merged, no other branch holds its head
        - list:
          - listitem:
            - text: "Write-up > Publish iter-1: completed"
          - listitem:
            - text: "Write-up > Draft iter-1: completed"
      - button "Archive anyway"
    `);
    await loses.getByRole("button", { name: "Cancel" }).click();
    await expect(loses).toBeHidden();
    await expect(row("Completed")).toBeVisible();
  });

  await test.step("merged, it is archived in peace", async () => {
    shop.git("merge", "-q", shop.git("branch", "--list", "pdo/run-*", "--format=%(refname:short)"));
    await archive();
    const confirm = page.getByRole("dialog", { name: "Archive this run?" });
    await expect(confirm.getByRole("group")).toHaveText("Its work is kept: no commit nor file only it holds.");
    await confirm.getByRole("button", { name: "Archive" }).click();
    await expect(confirm).toBeHidden();
    await expect(row("Completed")).toBeHidden();
    await expect(row("Completed, archived")).toBeVisible();
    expect(fs.readFileSync(`${shop.dir}/notes.txt`, "utf8")).toBe("draft\npublish\n");
  });

  await test.step("another day, the archived Run still gives its results", async () => {
    await page.goto("/");
    await page.reload();
    await list.getByRole("button", { name: /Archived$/ }).click();
    await row("Completed, archived").click();
    await expect(canvas).toMatchAriaSnapshot(cards("Completed", "Completed"));
    // Its diff went with its worktree.
    await panel.getByRole("tab", { name: "Diff" }).click();
    await expect(panel.getByRole("status")).toHaveText(/Diff not preserved/);
    await openNode(page, "Publish");
    await readReport();
  });
});
