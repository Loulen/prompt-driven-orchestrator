import { beforeEach, describe, expect, it, vi } from "vitest";

const { request } = vi.hoisted(() => ({ request: vi.fn() }));
vi.mock("../../shared/http/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/http/client")>()),
  request,
}));

import { createRun } from "./createRun";

beforeEach(() => {
  request.mockReset();
  request.mockResolvedValue({ run_id: "r1" });
});

const base = { pipeline: "p", input: "go", variables: {}, project_id: "proj" };

describe("createRun of a Run without repository (CORE-383)", () => {
  it("posts no_repo in the JSON body", async () => {
    await createRun({ ...base, no_repo: true });
    const body = request.mock.calls[0][2].body as Record<string, unknown>;
    expect(body.no_repo).toBe(true);
    expect(body.project_id).toBe("proj");
    expect(body).not.toHaveProperty("target_repo");
  });

  it("sends no_repo as the text « true » in the multipart body", async () => {
    await createRun({ ...base, no_repo: true, files: [new File(["x"], "notes.txt", { type: "text/plain" })] });
    const form = request.mock.calls[0][2].body as FormData;
    expect(form.get("no_repo")).toBe("true");
    expect(form.get("project_id")).toBe("proj");
    expect(form.has("target_repo")).toBe(false);
  });

  it("leaves no_repo out of a Run with a repository", async () => {
    await createRun({ ...base, target_repo: "/code/shop", files: [new File(["x"], "a.txt", { type: "text/plain" })] });
    expect((request.mock.calls[0][2].body as FormData).has("no_repo")).toBe(false);
  });
});
