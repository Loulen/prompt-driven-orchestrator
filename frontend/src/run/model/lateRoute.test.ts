import { describe, expect, it } from "vitest";
import { ApiError } from "../../shared/http/client";
import { alreadyRanOf } from "./lateRoute";

const body = { error: "next_node_already_ran", message: "x", already_ran: ["ship", "docs"] };

describe("alreadyRanOf", () => {
  it("reads the nodes of a route refused because it comes too late", () => {
    expect(alreadyRanOf(new ApiError("x", { status: 409, body }))).toEqual(["ship", "docs"]);
  });

  it("is null for any other error, or a refusal that names no node", () => {
    expect(alreadyRanOf(new ApiError("x", { status: 409, body: { error: "run_archived" } }))).toBeNull();
    expect(alreadyRanOf(new ApiError("x", { status: 500, body }))).toBeNull();
    expect(alreadyRanOf(new ApiError("x", { status: 409, body: { ...body, already_ran: [] } }))).toBeNull();
    expect(alreadyRanOf(new ApiError("x", { status: 409, body: { error: body.error } }))).toBeNull();
    expect(alreadyRanOf(new Error("x"))).toBeNull();
  });
});
