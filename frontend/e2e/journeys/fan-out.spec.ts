import { openNode } from "../world/canvas";
import { act, expect, test } from "../world/test";

test("a Run fans out over a list and converges on one node", async ({ page, world }) => {
  const shop = world.repository("shop", { "fr.txt": "\n", "de.txt": "\n", "es.txt": "\n" });
  world.pipeline("translate", {
    nodes: {
      Planner: {
        out: [{ name: "plan", frontmatter: { languages: { type: "list" } } }],
        prompt: act("List the languages.", `output plan "---\nlanguages: [fr, de, es]\n---\nThree languages."\nrun pdo complete`),
      },
      Translator: {
        in: ["plan"],
        out: ["done"],
        isolated_worktree: true,
        prompt: act(
          "Translate into your language.",
          `
language=$(item)
say "I translate into $language"
gate $language
echo "bonjour in $language" > $language.txt
output done "$language is done."
run pdo complete`,
        ),
      },
      Editor: {
        in: ["texts"],
        out: ["summary"],
        prompt: act("Gather them.", `output summary "$(input texts; cat fr.txt de.txt es.txt)"\nrun pdo complete`),
      },
    },
    wires: ["start -> Planner.task", "Planner.plan -> Translator.plan", "Translator.done -> Editor.texts", "Editor.summary -> end"],
    loops: [{ id: "each-language", kind: "collection", over: "languages", members: ["Translator"] }],
  });
  world.pdo("run", "create", "translate", "-i", "Translate the shop.", "--target-repo", shop.dir, "--name", "Translations");
  const list = page.getByRole("complementary").first();
  const canvas = page.getByRole("application");
  const panel = page.getByRole("complementary").last();
  const lap = async (state: string, n: number) => {
    await panel.getByRole("button", { name: /^Iteration \d of 3$/ }).click();
    await page.getByRole("menuitem", { name: new RegExp(`^${state} Iteration ${n}/3`) }).click();
  };

  await test.step("one agent per item of the list, all at work at once", async () => {
    await page.goto("/");
    await list.getByRole("button", { name: "Translations, Running" }).click();
    await openNode(page, "Translator");
    await expect(panel.getByRole("button", { name: "Iteration 3 of 3" })).toBeVisible();
    for (const [i, language] of ["fr", "de", "es"].entries()) {
      await lap("Running", i + 1);
      await expect(panel.locator(".xterm-rows")).toContainText(`I translate into ${language}`);
    }
  });

  await test.step("one of them ends: the others go on, the node they converge on waits", async () => {
    world.openGate("de");
    await lap("Completed", 2);
    await expect(panel.getByRole("button", { name: "Open done" }).first()).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - text: Planner
        - img "Completed"
      - group:
        - text: /^Translator/
        - img "Running"
      - group:
        - text: Editor
        - img "Pending"
    `);
  });

  await test.step("the last ones end: the Run converges once, and finishes", async () => {
    world.openGate("es");
    world.openGate("fr");
    await expect(list.getByRole("button", { name: "Translations, Completed" })).toBeVisible();
    await expect(canvas).toMatchAriaSnapshot(`
      - group:
        - text: Planner
        - img "Completed"
      - group:
        - text: /^Translator ⇉ 3\\/3 items/
        - img "Completed"
      - group:
        - text: Editor
        - img "Completed"
      - group:
        - text: End
        - img "Reached"
    `);
    await openNode(page, "Editor");
    await expect(panel).toMatchAriaSnapshot(`
      - text: Completed
      - heading "Editor" [level=2]
      - text: Iteration 1
      - tabpanel:
        - button "Open texts": texts
        - text: /^repeated 3 files/
    `);
  });

  await test.step("the last agent had every answer, in the order of the list, and every file", async () => {
    await panel.getByRole("button", { name: "Open summary" }).first().click();
    await expect(page.getByRole("dialog", { name: "summary" }).getByRole("paragraph")).toHaveText(
      "fr is done. de is done. es is done. bonjour in fr bonjour in de bonjour in es",
    );
  });
});
