import { describe, expect, it } from "vitest";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";
import type { SetAside } from "../../shared/generated/SetAside";
import { splitAnswer, threadItems } from "./conversation";
import { withSetAsideRows, type SetAsideThreadContext } from "./setAsideThread";

function msg(index: number, speaker: "agent" | "prompt", text: string): TranscriptEntry {
  return { kind: "message", index, speaker, text } as TranscriptEntry;
}

const RESUMED =
  "[pdo-runtime] PDO set this Run aside while it waited for a person: it resumes now on Runner `aws-2`. The person's answer follows.\n\n[pdo-answer]\nDrained until Enable.";

const shape = (items: { kind: string; text?: string; from?: string }[]) =>
  items.map((i) => (i.kind === "message" ? `${i.from}:${i.text}` : `${i.kind}:${i.text ?? ""}`));

describe("the first message of a resumed session", () => {
  it("reads as PDO's line, then the person's answer as their own row", () => {
    const items = threadItems([msg(0, "agent", "Q7?"), msg(1, "prompt", RESUMED)], false);
    expect(items.map((i) => i.kind)).toEqual(["message", "runtime", "message"]);
    expect(items[1]).toMatchObject({ kind: "runtime", text: expect.stringMatching(/^PDO set this Run aside/) });
    expect(items[1].kind === "runtime" && items[1].text).not.toContain("[pdo-answer]");
    expect(items[2]).toMatchObject({ kind: "message", from: "human", text: "Drained until Enable." });
    expect(new Set(items.map((i) => i.key)).size).toBe(3);
  });

  it("stays one PDO line without an answer", () => {
    expect(splitAnswer(" resumes now ")).toEqual(["resumes now", null]);
    expect(splitAnswer("resumes now\n\n[pdo-answer]\n")).toEqual(["resumes now", null]);
    expect(splitAnswer("resumes now\n\n[pdo-answer]\nblue\nplease")).toEqual(["resumes now", "blue\nplease"]);
  });
});

const SINCE = "2026-12-08T16:42:00Z";
function ctx(over: Partial<SetAsideThreadContext>): SetAsideThreadContext {
  return { nodeId: "grill", iter: 1, nodeIter: 1, nodeSetAside: true, setAside: null, lastResume: null, ...over };
}
const setAside = (over: Partial<SetAside>): SetAside => ({ since: SINCE, runner_name: "aws-1", phase: "set_aside", ...over });

describe("PDO's set-aside rows in the thread", () => {
  const base = threadItems([msg(0, "agent", "Q7?")], false);

  it("follow the Transcript while the node is set aside: the line, the answer kept, the Reprise", () => {
    const rows = withSetAsideRows(
      base,
      ctx({
        setAside: setAside({ phase: "resuming", resuming_on: "aws-1", answers: [{ node_id: "grill", iter: 1, text: "Drained." }] }),
      }),
    );
    expect(shape(rows)).toEqual([
      "agent:Q7?",
      expect.stringMatching(/^runtime:set aside at .* · its place on aws-1 is free · your answer resumes it$/),
      "human:Drained.",
      "runtime:resuming on aws-1 · your answer is delivered once the agent is back",
    ]);
  });

  it("are absent on an older iteration, and on a Run on its Runner", () => {
    expect(withSetAsideRows(base, ctx({ setAside: setAside({}), iter: 0 }))).toBe(base);
    expect(withSetAsideRows(base, ctx({ nodeSetAside: false }))).toBe(base);
  });

  it("say where it resumed, after the answer the resumed session read", () => {
    const items = threadItems([msg(0, "agent", "Q7?"), msg(1, "prompt", RESUMED), msg(2, "agent", "Noted.")], false);
    const rows = withSetAsideRows(
      items,
      ctx({ nodeSetAside: false, lastResume: { at: "2026-12-08T17:10:00Z", runner_name: "aws-2", took_ms: 18_000, nodes: ["grill"] } }),
    );
    expect(shape(rows).map((s) => s.slice(0, 18))).toEqual([
      "agent:Q7?",
      "runtime:PDO set th",
      "human:Drained unti",
      "runtime:resumed on",
      "agent:Noted.",
    ]);
  });

  it("say where it resumed after PDO's last line when nobody answered", () => {
    const items = threadItems(
      [msg(0, "agent", "Q7?"), msg(1, "prompt", "[pdo-runtime] resumes now"), msg(2, "agent", "Still waiting.")],
      false,
    );
    const rows = withSetAsideRows(items, ctx({ nodeSetAside: false, lastResume: { at: SINCE, runner_name: "aws-1" } }));
    expect(rows.map((r) => r.kind)).toEqual(["message", "runtime", "runtime", "message"]);
    expect(rows[2].key).toBe("resumed");
  });
});
