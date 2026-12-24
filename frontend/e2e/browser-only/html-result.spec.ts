import { openNode } from "../world/canvas";
import { act, expect, test } from "../world/test";

// An agent's HTML page is read inside PDO, whose daemon takes orders from any page of its origin:
// its scripts must never run (ADR-0028). Only a browser knows whether they did.

test("an HTML result is drawn, and none of its scripts run", async ({ page, world }) => {
  const shop = world.repository("shop");
  const hostile = `<!doctype html>
<title>Sales</title>
<style>h1 { color: rgb(1, 2, 3) }</style>
<h1>Quarterly sales</h1>
<p id="proof">untouched</p>
<img src="missing.png" onerror="document.getElementById('proof').textContent = 'an attribute ran'">
<script>document.getElementById("proof").textContent = "a script ran"; alert("a script ran"); top.location = "https://example.com";</script>`;
  world.pipeline("report", {
    nodes: {
      Analyst: {
        out: [{ name: "page", port_type: "html" }],
        prompt: act("Draw it.", `output page <<'HTML'\n${hostile}\nHTML\nrun pdo complete`),
      },
    },
    wires: ["start -> Analyst.task", "Analyst.page -> end"],
  });
  world.pdo("run", "create", "report", "-i", "Sales.", "--target-repo", shop.dir, "--name", "Sales");
  const dialogs: string[] = [];
  page.on("dialog", (dialog) => {
    dialogs.push(dialog.message());
    void dialog.dismiss();
  });

  // The browser says each time that it refused to run one.
  world.expectedErrors.push(/^Blocked script execution in 'about:srcdoc'/);
  await page.goto("/");
  await page.getByRole("button", { name: "Sales, Completed" }).click();
  await openNode(page, "Analyst");
  await page.getByRole("complementary").last().getByRole("button", { name: "Open page" }).first().click();
  const drawn = page.frameLocator("iframe");
  await expect(drawn.getByRole("heading", { name: "Quarterly sales" })).toHaveCSS("color", "rgb(1, 2, 3)");
  await expect(drawn.locator("#proof")).toHaveText("untouched");
  expect(dialogs).toEqual([]);
  expect(page.url()).toContain(world.url);
});
