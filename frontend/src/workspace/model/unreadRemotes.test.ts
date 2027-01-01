import { describe, expect, it } from "vitest";
import type { BranchRef } from "../../shared/generated/BranchRef";
import { fetchErrorOf, neededUnreadRemote, unreadRemoteOf } from "./unreadRemotes";

const unread = (remote: string) => ({
  remote,
  url: `https://${remote}.example/app.git`,
  host: `${remote}.example`,
  message: `${remote} refused`,
});
const branch = (kind: "local" | "remote", upstream: string | null = null) =>
  ({ name: "x", kind, upstream }) as BranchRef;

describe("the remotes a fetch could not read", () => {
  it("a tracking ref belongs to the longest remote name", () => {
    const both = [unread("team"), unread("team/fork")];
    expect(unreadRemoteOf("team/fork/x", both)?.remote).toBe("team/fork");
    expect(unreadRemoteOf("team/x", both)?.remote).toBe("team");
    expect(unreadRemoteOf("teams/x", both)).toBeUndefined();
    expect(unreadRemoteOf(null, both)).toBeUndefined();
  });

  it("only a branch of the unread remote is refused, never a local one", () => {
    const second = [unread("second")];
    expect(neededUnreadRemote("second/x", branch("remote"), second)?.host).toBe("second.example");
    expect(neededUnreadRemote("second/x", undefined, second)?.host).toBe("second.example");
    expect(neededUnreadRemote("origin/main", branch("remote"), second)).toBeUndefined();
    expect(neededUnreadRemote("main", branch("local", "second/main"), second)).toBeUndefined();
  });

  it("the numbers of a branch are unknown when its own remote was not read", () => {
    const origin = { kind: "auth" as const, message: "origin refused" };
    const second = [unread("second")];
    expect(fetchErrorOf("origin/main", branch("remote"), null, second)).toBeNull();
    expect(fetchErrorOf("main", branch("local", "second/main"), null, second)?.message).toBe("second refused");
    // One remote: the repository's failure, whatever the branch.
    expect(fetchErrorOf("main", branch("local"), origin, [])).toBe(origin);
    // `origin` failed, not the remote this branch comes from.
    expect(fetchErrorOf("second/x", branch("remote"), origin, [unread("origin")])).toBeNull();
  });
});
