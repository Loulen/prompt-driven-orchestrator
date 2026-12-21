import { describe, expect, it } from "vitest";
import type { PageMount } from "../../shared/generated/PageMount";
import { changesRunPages, nodePagesOf } from "./nodePages";

const mount = (name: string, run_id: string | null, node_id: string | null, created_at: string): PageMount => ({
  name,
  directory: `/srv/${name}`,
  run_id,
  node_id,
  created_at,
  owner: null,
  project_id: null,
  guide: null,
});

describe("the pages of a node", () => {
  const mounts = [
    mount("prototype", "r1", "ask", "2026-12-21T10:00:00Z"),
    mount("other-node", "r1", "build", "2026-12-21T10:05:00Z"),
    mount("other-run", "r2", "ask", "2026-12-21T10:06:00Z"),
    mount("by-hand", null, null, "2026-12-21T10:07:00Z"),
    mount("grilling", "r1", "ask", "2026-12-21T10:10:00Z"),
  ];

  it("are the mounts that node of that Run is the author of, the newest first", () => {
    expect(nodePagesOf(mounts, "r1", "ask").map((m) => m.name)).toEqual(["grilling", "prototype"]);
  });

  it("are none for a node that mounted nothing", () => {
    expect(nodePagesOf(mounts, "r1", "review")).toEqual([]);
  });
});

describe("a message that changes the pages of a Run", () => {
  const event = (kind: string, payload: Record<string, unknown> | null, run_id = "r1") => ({
    type: "event",
    event: { run_id, kind, payload },
  });

  it("is a page_mount command of an agent of that Run", () => {
    expect(changesRunPages(event("command_issued", { command: "page_mount.mounted" }), "r1")).toBe(true);
    expect(changesRunPages(event("command_issued", { command: "page_mount.unmounted" }), "r1")).toBe(true);
  });

  it("is the archive of that Run, and a resync", () => {
    expect(changesRunPages(event("run_archived", null), "r1")).toBe(true);
    expect(changesRunPages({ type: "resync" }, "r1")).toBe(true);
  });

  it("is not another Run's, another command, nor another event", () => {
    expect(changesRunPages(event("command_issued", { command: "page_mount.mounted" }, "r2"), "r1")).toBe(false);
    expect(changesRunPages(event("command_issued", { command: "other" }), "r1")).toBe(false);
    expect(changesRunPages(event("node_started", null), "r1")).toBe(false);
    expect(changesRunPages({ type: "pipeline_changed" }, "r1")).toBe(false);
  });
});
