import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../../shared/http/client";
import { resetToasts, useToasts } from "../../shared/ui/toast";
import { checkArchive, cleanupRun } from "./commands";

function captureFetch(status: number, body: unknown) {
  const fn = vi.fn<(url: string, init?: RequestInit) => Promise<unknown>>(async () => ({
    ok: status >= 200 && status < 300,
    status,
    json: async () => body,
    text: async () => JSON.stringify(body),
  }));
  vi.stubGlobal("fetch", fn);
  return fn;
}

const refusedBody = {
  error: "work_not_retained",
  message: "1 run(s) hold work archiving would lose in 1 repository(ies); archive with force to lose it",
  runs: [{ run_id: "r1", repos: [{ repo: "/pdo", reason: "uncommitted", commits: [], files: ["a.txt"] }] }],
};

beforeEach(() => resetToasts());
afterEach(() => vi.unstubAllGlobals());

describe("archiving a Run (CORE-584)", () => {
  it("sends force only when asked", async () => {
    const fetchMock = captureFetch(200, { status: "archived" });
    await cleanupRun("r1");
    await cleanupRun("r1", { force: true });
    expect(JSON.parse(fetchMock.mock.calls[0][1]?.body as string)).toEqual({ kind: "cleanup_run" });
    expect(JSON.parse(fetchMock.mock.calls[1][1]?.body as string)).toEqual({ kind: "cleanup_run", force: true });
  });

  it("leaves a work_not_retained refusal to its caller: rejected with its body, never toasted", async () => {
    captureFetch(409, refusedBody);
    const err = await cleanupRun("r1").catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect((err as ApiError).body).toEqual(refusedBody);
    expect(useToasts.getState().toasts).toHaveLength(0);
  });

  it("still toasts any other refusal", async () => {
    captureFetch(409, { error: "run has 1 live child run(s); stop them before archiving the parent" });
    await cleanupRun("r1").catch(() => {});
    expect(useToasts.getState().toasts).toEqual([expect.objectContaining({ kind: "error" })]);
  });

  it("reads the dry run's verdict", async () => {
    const fetchMock = captureFetch(200, { ...refusedBody, dry_run: true, retained: false, would_archive: ["r1"] });
    const verdict = await checkArchive("r1");
    expect(JSON.parse(fetchMock.mock.calls[0][1]?.body as string)).toEqual({ kind: "cleanup_run", dry_run: true });
    expect(verdict).toEqual({ retained: false, losses: refusedBody.runs });

    captureFetch(200, { runs: [], dry_run: true, retained: true, would_archive: ["r1"] });
    await expect(checkArchive("r1")).resolves.toEqual({ retained: true, losses: [] });
  });
});
