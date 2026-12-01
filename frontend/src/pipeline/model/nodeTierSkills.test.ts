import { describe, expect, it } from "vitest";
import { nodeTierSkills } from "./nodeTierSkills";
import type { ActiveSkill } from "../../shared/generated/ActiveSkill";

const shipper = { id: "trust/shipper", name: "shipper" };
const review = { id: "review", name: "review" };

describe("nodeTierSkills — the Node tier handed to the node/config sections", () => {
  it("is the node's own skills, id and name, on a template", () => {
    expect(nodeTierSkills([shipper, review], undefined)).toEqual([shipper, review]);
  });

  it("is empty when the node selects no skill", () => {
    expect(nodeTierSkills(undefined, undefined)).toEqual([]);
    expect(nodeTierSkills([], null)).toEqual([]);
  });

  it("keeps only the Node tier of the skills frozen at spawn, with their names", () => {
    const frozen: ActiveSkill[] = [
      { id: "pdo-interactive", name: "pdo-interactive", tiers: ["instance"] },
      { id: "team", name: "team", tiers: ["project", "run"] },
      { id: "trust/shipper", name: "shipper (renamed)", tiers: ["instance", "node"] },
    ];
    expect(nodeTierSkills([review], frozen)).toEqual([{ id: "trust/shipper", name: "shipper (renamed)" }]);
  });

  it("is empty for a NodeRun that spawned with no skill of the Node tier, whatever the node holds now", () => {
    expect(nodeTierSkills([shipper], [{ id: "x", name: "x", tiers: ["run"] }])).toEqual([]);
  });

  it("falls back to the node's skills for a NodeRun that has not spawned", () => {
    expect(nodeTierSkills([shipper], null)).toEqual([shipper]);
  });
});
