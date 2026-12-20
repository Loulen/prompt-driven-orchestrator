import assert from "node:assert/strict";
import { test } from "node:test";
import { languageFaults } from "../lib/language.mjs";
import { parseFragment } from "../lib/fragments.mjs";

test("an entry is in English, cites no ticket, no issue, no ADR draft, each fault with its line", () => {
  const faults = languageFaults("CHANGELOG.md", "## 2.1.0\n\n- Faster (CORE-158)\n- Fixed #12\n- Plus rapide, déjà\n- See ADR draft-new-rule\n- « x »");
  assert.equal(faults.length, 5, faults.join("\n"));
  assert.match(faults[0], /^CHANGELOG.md line 3: ticket id CORE-158: .*without the ticket id/);
  assert.match(faults[1], /^CHANGELOG.md line 4: issue number/);
  assert.match(faults[2], /^CHANGELOG.md line 5: not English \(é\)/);
  assert.match(faults[3], /^CHANGELOG.md line 6: ADR draft draft-new-rule/);
  assert.match(faults[4], /line 7: not English \(«\).*instead of « »/);
});

test("standard names, entities and a draft path pattern are no fault", () => {
  assert.deepEqual(languageFaults("C", "- UTF-8, SHA-256, ISO-8601, RFC-3339\n- An &#39; entity\n- `docs/adr/draft-<slug>.md`"), []);
});

test("a fragment breaking a rule is refused, with the line in its file", () => {
  assert.throws(() => parseFragment("CORE-1-a.md", "---\nlevel: patch\n---\n\n- Fixed (CORE-158)\n"), /changelog.d\/CORE-1-a.md line 5: ticket id CORE-158/);
});
