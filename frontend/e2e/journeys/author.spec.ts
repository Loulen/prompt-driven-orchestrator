import { Canvas } from "../world/canvas";
import { act, expect, test } from "../world/test";

test("a pipeline with a condition and a loop: drawn by hand, saved, launched", async ({ page, world }) => {
  const shop = world.repository("shop", { "price.txt": "10\n" });
  const canvas = new Canvas(page);
  const list = page.getByRole("complementary").first();
  const panel = page.getByRole("complementary").last();
  const tools = page.getByRole("toolbar", { name: "Canvas tools" });
  const add = async () => {
    await tools.getByRole("button", { name: "Add" }).click();
    await page.getByRole("menuitem", { name: "Node", exact: true }).click();
  };
  const drawn = `
    - application:
      - text: verdict = PASS else
      - button "max 3"
      - group: Start
      - group: End
      - group:
        - img "Agent"
        - text: Fixer inherit run
        - img "markdown"
        - text: patch
      - group:
        - img "Agent"
        - text: Reviewer inherit run
        - img "markdown"
        - text: review
  `;
  const wires = canvas.root.getByRole("group", { name: /^Edge/ });

  await test.step("a new pipeline is a Start and an End, and a warning that it leads nowhere", async () => {
    await page.goto("/");
    await list.getByRole("tab", { name: "Pipelines" }).click();
    await list.getByRole("button", { name: "New pipeline" }).first().click();
    const creation = page.getByRole("dialog", { name: "New Pipeline" });
    await creation.getByRole("textbox").fill("fix-bug");
    await creation.getByRole("button", { name: "Create" }).click();
    await expect(page.getByRole("tab", { name: /^fix-bug.yaml/ })).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "Start is connected to no node" })).toBeVisible();
  });

  await test.step("two agents, one hands over to the other, who gives a verdict", async () => {
    await canvas.place("End", 640, 800);
    await canvas.place("Start", 640, 220);
    await add();
    await canvas.place("implementer", 640, 360);
    await canvas.card("implementer").click();
    await panel.getByRole("textbox", { name: "Name", exact: true }).fill("Fixer");
    await panel.getByRole("textbox", { name: "Prompt" }).fill(act("Fix the bug.", `echo "lap $(lap)" >> price.txt\noutput patch "Fixed, lap $(lap)."\nrun pdo complete`));
    await panel.getByRole("textbox", { name: "Port name" }).fill("patch");
    await add();
    await canvas.place("implementer", 640, 590);
    await canvas.card("implementer").click();
    await panel.getByRole("textbox", { name: "Name", exact: true }).fill("Reviewer");
    await panel.getByRole("textbox", { name: "Prompt" }).fill(
      act("Review the fix.", `[ "$(lap)" = 2 ] && verdict=PASS || verdict=FAIL\noutput review "---\nverdict: $verdict\n---\nI read lap $(lap)."\nrun pdo complete`),
    );
    await panel.getByRole("textbox", { name: "Port name" }).fill("review");
    await panel.getByRole("button", { name: "field", exact: true }).click();
    await panel.getByRole("textbox", { name: "Field name" }).fill("verdict");
    await panel.getByRole("combobox", { name: "Field type" }).selectOption("enum");
    await panel.getByRole("textbox", { name: "Allowed value" }).fill("PASS");
    await panel.getByRole("button", { name: "Add value" }).click();
    await panel.getByRole("textbox", { name: "Allowed value" }).fill("FAIL");
    await panel.getByRole("textbox", { name: "Allowed value" }).press("Enter");
  });

  await test.step("wires, a condition on the way out, a way back for the rest", async () => {
    await canvas.wire("Start", "Fixer", "bottom");
    await canvas.wire("Fixer", "Reviewer", "bottom");
    await canvas.wire("Reviewer", "End", "bottom");
    await canvas.wire("Reviewer", "Fixer");
    await canvas.pick(2);
    await panel.getByRole("button", { name: "Add condition" }).click();
    await panel.getByRole("button", { name: "Value" }).click();
    await page.getByRole("option", { name: "PASS" }).click();
    await canvas.pick(3);
    await panel.getByRole("switch", { name: /^Default branch/ }).click();
    await canvas.root.getByRole("button", { name: "max 5" }).click();
    await panel.getByRole("spinbutton", { name: "max_iter" }).fill("3");
    await panel.getByRole("spinbutton", { name: "max_iter" }).press("Tab");

    await expect(canvas.root).toMatchAriaSnapshot(drawn);
    await expect(wires).toHaveCount(4);
  });

  await test.step("a card deleted by mistake takes its wires away; undone, everything is back", async () => {
    await canvas.card("Reviewer").click({ button: "right" });
    await page.getByRole("menuitem", { name: "Delete" }).click();
    await expect(canvas.card("Reviewer")).toBeHidden();
    await expect(wires).toHaveCount(1);
    await page.keyboard.press("Control+z");
    await expect(canvas.root).toMatchAriaSnapshot(drawn);
    await expect(wires).toHaveCount(4);
  });

  await test.step("saved as a version, it is the same after a reload", async () => {
    await page.keyboard.press("Control+s");
    const save = page.getByRole("dialog", { name: "Save fix-bug" });
    await save.getByRole("textbox", { name: "Version title" }).fill("Fix and review");
    await save.getByRole("button", { name: "Save v2" }).click();
    await expect(save).toBeHidden();
    await expect(list.getByRole("button", { name: /^Select fix-bug .* v2 / })).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "Start is connected" })).toBeHidden();
    await page.reload();
    await expect(canvas.root).toMatchAriaSnapshot(drawn);
    await expect(wires).toHaveCount(4);
  });

  await test.step("launched from the form", async () => {
    await page.getByRole("banner").getByRole("button", { name: "New run" }).click();
    const form = page.getByRole("dialog", { name: "New Run" });
    await form.getByRole("textbox", { name: "Target repository" }).fill(shop.dir);
    await form.getByRole("textbox", { name: "Prompt" }).fill("The price is wrong.");
    await form.getByRole("button", { name: "Pipeline", exact: true }).click();
    // Nobody has validated it yet: the form offers it apart.
    await page.getByRole("menuitem", { name: "Show test pipelines" }).click();
    await page.getByRole("menuitem", { name: /^fix-bug/ }).click();
    await form.getByRole("button", { name: "Run Ctrl" }).click();
  });

  await test.step("it loops as drawn: FAIL sends the review back, PASS lets it out on the second lap", async () => {
    await expect(list.getByRole("button", { name: /^Untitled run .*, Completed$/ })).toBeVisible();
    await expect(canvas.root).toMatchAriaSnapshot(`
      - application:
        - text: verdict = PASS else
        - button "2/3 ~$0.8000"
        - group: Start
        - group:
          - text: End
          - img "Reached"
        - group:
          - text: Fixer
          - img "Completed"
        - group:
          - text: Reviewer
          - img "Completed"
    `);
    const branch = shop.git("branch", "--list", "pdo/run-*", "--format=%(refname:short)");
    expect(shop.git("show", `${branch}:price.txt`)).toBe("10\nlap 1\nlap 2");
  });
});
