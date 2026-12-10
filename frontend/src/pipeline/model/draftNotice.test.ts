import { describe, expect, it } from "vitest";
import type { Actor } from "../../shared/generated/Actor";
import type { DraftNotice } from "../../shared/generated/DraftNotice";
import type { DraftNoticeEntry } from "../store/editState";
import { assistantOwner, fieldsLabel, myActor, withNotice, writerName } from "./draftNotice";

describe("draftNotice", () => {
  it("names a few fields and counts the others", () => {
    expect(fieldsLabel([])).toBe("");
    expect(fieldsLabel(["prompt of reviewer"])).toBe("prompt of reviewer");
    expect(fieldsLabel(["a", "b"])).toBe("a and b");
    expect(fieldsLabel(["a", "b", "c", "d", "e", "f"])).toBe("a, b, c, d and 2 more");
  });

  it("says whose assistant changed the draft", () => {
    const notice: Extract<DraftNotice, { kind: "assistant" }> = {
      kind: "assistant",
      actor: { kind: "identified", namespace: "t", id: "alice" },
      display: { name: "Alice Martin", avatar_url: null },
      fields: [],
    };
    expect(assistantOwner(notice, { kind: "identified", namespace: "t", id: "alice" })).toBe("Your");
    expect(assistantOwner(notice, { kind: "local_operator" })).toBe("Alice Martin's");
    expect(assistantOwner({ ...notice, display: null }, null)).toBe("alice (t)'s");
  });

  it("says who wrote from the command line", () => {
    const alice: Actor = { kind: "identified", namespace: "t", id: "alice" };
    const notice: DraftNotice = { kind: "command_line", actor: alice, display: null, fields: [] };
    expect(writerName(notice, alice)).toBe("You");
    expect(writerName(notice, null)).toBe("alice (t)");
  });

  it("keeps a run of writes from one hand on one line, its fields added", () => {
    const alice: Actor = { kind: "identified", namespace: "t", id: "alice" };
    const bob: Actor = { kind: "identified", namespace: "t", id: "bob" };
    type Kind = "command_line" | "assistant";
    const write = (id: number, actor: Actor, fields: string[], kind: Kind = "command_line"): DraftNoticeEntry => ({
      id,
      notice: { kind, actor, display: null, fields },
    });
    const file = (id: number): DraftNoticeEntry => ({
      id,
      notice: { kind: "external_edit", file: "f.yaml", version: { number: id, title: "" }, fields: [] },
    });
    let notices = withNotice([], write(1, alice, ["name of a"]));
    notices = withNotice(notices, write(2, bob, ["name of b"]));
    notices = withNotice(notices, write(3, alice, ["name of a", "prompt of a"]));
    expect(notices.map((e) => e.id)).toEqual([2, 3]);
    expect(notices[1].notice.fields).toEqual(["name of a", "prompt of a"]);
    // A library assistant's save is another line; each file written outside too.
    notices = withNotice(notices, write(4, alice, [], "assistant"));
    notices = withNotice(withNotice(notices, file(5)), file(6));
    expect(notices.map((e) => e.id)).toEqual([2, 3, 4, 5, 6]);
  });

  it("names an element merged on one line as it now stands", () => {
    const alice: Actor = { kind: "identified", namespace: "t", id: "alice" };
    const write = (id: number, fields: string[]) => ({
      id,
      notice: { kind: "command_line" as const, actor: alice, display: null, fields },
    });
    let notices = withNotice([], write(1, ["name of r", "edge r → ghost"]));
    notices = withNotice(notices, write(2, ["edge r → ghost removed", "prompt of r"]));
    expect(notices[0].notice.fields).toEqual(["name of r", "edge r → ghost removed", "prompt of r"]);
    notices = withNotice(notices, write(3, ["edge r → ghost"]));
    expect(notices[0].notice.fields).toEqual(["name of r", "prompt of r", "edge r → ghost"]);
    notices = withNotice(notices, write(4, ["new node x", "name of x"]));
    notices = withNotice(notices, write(5, ["node x removed"]));
    expect(notices[0].notice.fields).toEqual([
      "name of r",
      "prompt of r",
      "edge r → ghost",
      "node x removed",
    ]);
  });

  it("finds the Actor of this tab's connection", () => {
    const me = { kind: "local_operator" } as const;
    const participant = {
      connection: "4",
      actor: me,
      display: null,
      can_write: true,
      assistant: false,
      selection: null,
      typing: null,
    };
    expect(myActor([participant], "4")).toEqual(me);
    expect(myActor([participant], "5")).toBeNull();
  });
});
