import { describe, expect, it } from "vitest";
import type { SetAside } from "../../shared/generated/SetAside";
import { keptStatus, replyOffered, sentOutcome } from "./reply";
import {
  awaitingNodes,
  clockOf,
  nodeShowsSetAside,
  resumedLine,
  setAsideBanner,
  setAsideCanvasLine,
  setAsideListLine,
  setAsideThread,
  setAsideTip,
} from "./setAside";

const SINCE = "2026-12-08T16:42:00Z";
const AT = clockOf(SINCE);

function aside(over: Partial<SetAside> = {}): SetAside {
  return { since: SINCE, runner: "r-1", runner_name: "aws-1", phase: "set_aside", ...over };
}

const KEPT = { answers: [{ node_id: "grill", iter: 1, text: "Drained until Enable." }] };

describe("the clock of a set-aside", () => {
  it("reads hours and minutes, local time, 24 h", () => {
    const d = new Date(SINCE);
    const expected = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
    expect(clockOf(SINCE)).toBe(expected);
    expect(clockOf("not a date")).toBe("not a date");
  });
});

describe("the line above the canvas of a Run set aside", () => {
  it("says since when, how many nodes await you, and that an answer resumes it", () => {
    expect(setAsideCanvasLine(aside(), 1)).toMatchObject({
      tone: "skipped",
      icon: "moon",
      text: `Set aside since ${AT} · 1 node awaits you · it takes no place; an answer resumes it`,
    });
    expect(awaitingNodes(2)).toBe("2 nodes await you");
  });

  it("says where it resumes while its Reprise is under way", () => {
    expect(setAsideCanvasLine(aside({ phase: "resuming", resuming_on: "aws-1" }), 1)).toMatchObject({
      tone: "running",
      icon: "spinner",
      text: "Resuming on aws-1…",
    });
  });

  it("says its place in line and that the answer is kept while it waits for a Runner", () => {
    expect(setAsideCanvasLine(aside({ phase: "waiting", queue_rank: 1, ...KEPT }), 1)).toMatchObject({
      tone: "skipped",
      icon: "hourglass",
      text: "Waiting for a Runner to resume · 1st in line · your answer is kept",
    });
    expect(setAsideCanvasLine(aside({ phase: "waiting" }), 1)?.text).toBe("Waiting for a Runner to resume");
  });

  it("is absent on a Run on its Runner", () => {
    expect(setAsideCanvasLine(undefined, 0)).toBeNull();
  });
});

describe("the Runs list line of a Run set aside", () => {
  it("follows its Reprise", () => {
    expect(setAsideListLine(aside())).toBe("set aside · awaits you · no place taken");
    expect(setAsideListLine(aside({ phase: "waiting", queue_rank: 2 }))).toBe("waiting for a Runner to resume · 2nd");
    expect(setAsideListLine(aside({ phase: "resuming", resuming_on: "aws-2" }))).toBe("resuming on aws-2…");
  });
});

describe("a node shown set aside", () => {
  it("is marked so in a Run set aside, until its Reprise is under way", () => {
    expect(nodeShowsSetAside({ set_aside: true }, aside())).toBe(true);
    expect(nodeShowsSetAside({ set_aside: true }, aside({ phase: "waiting" }))).toBe(true);
    expect(nodeShowsSetAside({ set_aside: true }, aside({ phase: "resuming" }))).toBe(false);
    expect(nodeShowsSetAside({ set_aside: false }, aside())).toBe(false);
    expect(nodeShowsSetAside({ set_aside: true }, null)).toBe(false);
  });
});

describe("the banner of a node set aside", () => {
  it("says its session stopped and its place went back, with Resume", () => {
    expect(setAsideBanner(aside())).toEqual({
      tone: "skipped",
      title: "Set aside",
      text: `its session stopped at ${AT} and gave its place on aws-1 back · an answer resumes it here or on another Runner`,
      resume: true,
    });
  });

  it("says what comes back while it resumes, and that the answer waits for it", () => {
    expect(setAsideBanner(aside({ phase: "resuming", resuming_on: "aws-1" }))).toEqual({
      tone: "running",
      title: "Resuming on aws-1",
      text: "its conversation and its files come back · about 20 s · your answer goes in once it is back",
      resume: false,
    });
  });

  it("says why it waits and its place in line", () => {
    expect(setAsideBanner(aside({ phase: "waiting", queue_rank: 1, ...KEPT }))).toMatchObject({
      tone: "skipped",
      title: "Waiting for a Runner to resume · 1st in line",
      text: "every Runner that carries it is full · your answer is kept",
      resume: false,
    });
  });

  it("says the Runner it was given to drains rather than that every Runner is full", () => {
    const because = "the Runner aws-1 it was given to drains: it waits for another one";
    expect(setAsideBanner(aside({ phase: "waiting", queue_rank: 1, waits_because: because }))).toMatchObject({
      text: `${because} · it resumes first`,
    });
    expect(setAsideCanvasLine(aside({ phase: "waiting", waits_because: because }), 1)?.title).toBe(
      `${because[0].toUpperCase()}${because.slice(1)}. It resumes first, ahead of the new Runs.`,
    );
    expect(setAsideThread(aside({ phase: "waiting", waits_because: because }), "grill", 1).phase).toBe(because);
  });
});

describe("PDO's lines in a set-aside node's Conversation", () => {
  it("says it was set aside, and nothing more until someone answers", () => {
    expect(setAsideThread(aside(), "grill", 1)).toEqual({
      setAside: `set aside at ${AT} · its place on aws-1 is free · your answer resumes it`,
      answer: null,
      phase: null,
    });
  });

  it("shows the answer kept for this node's iteration, then where its Reprise stands", () => {
    const resuming = setAsideThread(aside({ phase: "resuming", resuming_on: "aws-1", ...KEPT }), "grill", 1);
    expect(resuming.answer).toBe("Drained until Enable.");
    expect(resuming.phase).toBe("resuming on aws-1 · your answer is delivered once the agent is back");
    const waiting = setAsideThread(aside({ phase: "waiting", queue_rank: 1, ...KEPT }), "grill", 1);
    expect(waiting.phase).toBe("no free place on a Runner that carries it · 1st in line · your answer is kept");
    expect(setAsideThread(aside(KEPT), "other", 1).answer).toBeNull();
    expect(setAsideThread(aside(KEPT), "grill", 2).answer).toBeNull();
  });

  it("says a refused Reprise", () => {
    expect(setAsideThread(aside({ refusal: "no Runner carries it" }), "grill", 1).phase).toBe(
      "resume refused: no Runner carries it",
    );
  });

  it("promises the files of a Run without a repository only on the Runner it left", () => {
    expect(setAsideTip(aside())).toContain("resumes it, with its conversation and its files.");
    const tip = setAsideTip(aside({ no_repo: true }));
    expect(tip).toContain("with its conversation; without a repository, its files come back only on aws-1.");
    expect(setAsideCanvasLine(aside({ no_repo: true }), 1)?.title).toBe(tip);

    const back = aside({ no_repo: true, phase: "resuming", resuming_on: "aws-1" });
    expect(setAsideBanner(back).text).toContain("its conversation and its files come back");
    const elsewhere = { ...back, resuming_on: "aws-2" };
    expect(setAsideBanner(elsewhere).text).toBe(
      "its conversation comes back, its folder is empty there · about 20 s · your answer goes in once it is back",
    );
    expect(setAsideCanvasLine(elsewhere, 1)?.title).toBe(
      "Its conversation comes back, its folder is empty there, in about 20 s.",
    );
    const last = { at: SINCE, runner_name: "aws-2", from_name: "aws-1", folder_empty: true };
    expect(resumedLine(last, "grill")).toBe(
      `resumed on aws-2 at ${AT} (was on aws-1) · its conversation came back, its folder is empty`,
    );
  });

  it("says where and how fast the node resumed, for the nodes it resumed", () => {
    const last = { at: "2026-12-08T17:10:00Z", runner_name: "aws-2", from_name: "aws-1", took_ms: 18_200, nodes: ["grill"] };
    expect(resumedLine(last, "grill")).toBe(
      `resumed on aws-2 at ${clockOf(last.at)} (was on aws-1) · 18 s · its conversation and its files came back`,
    );
    expect(resumedLine(last, "intake")).toBeNull();
    expect(resumedLine({ ...last, from_name: "aws-2", nodes: [] }, "intake")).toBe(
      `resumed on aws-2 at ${clockOf(last.at)} · 18 s · its conversation and its files came back`,
    );
    expect(resumedLine(null, "grill")).toBeNull();
  });
});

describe("the Réponse to a node set aside", () => {
  it("is offered though its session is stopped, on its current iteration only", () => {
    const node = { iter: 2, set_aside: true };
    expect(replyOffered({ node, iter: 2, live: false, isScript: false })).toBe(true);
    expect(replyOffered({ node, iter: 1, live: false, isScript: false })).toBe(false);
    expect(replyOffered({ node: { iter: 2 }, iter: 2, live: false, isScript: false })).toBe(false);
  });

  it("says where the Reprise it asked for stands", () => {
    expect(keptStatus({ iter: 1, phase: "resuming", runner_name: "aws-1" })).toBe(
      "Sent · it resumes on aws-1, the answer follows",
    );
    expect(keptStatus({ iter: 1, phase: "waiting" })).toBe("Kept · delivered when it resumes");
    expect(keptStatus({ iter: 1, phase: "set_aside", refusal: "no Runner carries it" })).toBe(
      "Kept · no Runner carries it",
    );
  });

  it("reads the daemon's answer as kept when the node was set aside", () => {
    expect(sentOutcome({ pilot_elsewhere: false })).toEqual({ kind: "sent", pilotElsewhere: false });
    expect(sentOutcome({ pilot_elsewhere: false, set_aside: { iter: 1, phase: "waiting" } })).toEqual({
      kind: "kept",
      resume: { iter: 1, phase: "waiting" },
    });
  });
});
