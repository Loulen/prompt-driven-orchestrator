/**
 * CORE-490: the live artifacts in the Files of the Mode Chat: listed under the
 * Outputs, for the iteration or all of them; a write pulses the row once; a
 * click opens the enlarged panel. `fetchNodeIO` and the files are mocked.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { forgetArtifactReads } from "../../store/useArtifactText";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import type { NodeIO } from "../../api/nodes";

let io: Record<number, NodeIO> = {};
vi.mock("../../api/nodes", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchNodeIO: async (_r: string, _n: string, iter: number) => io[iter] ?? { inputs: [], outputs: [], live: [] },
}));
let texts: Record<string, string> = {};
vi.mock("../../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchArtifact: async (_r: string, path: string) => texts[path] ?? "",
}));

const { default: ChatFiles } = await import("./ChatFiles");

const TABLE = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';

const liveArtifact = (name: string, iter: number, updated_at = "2026-12-08T12:07:00Z"): LiveArtifactIO => ({
  name,
  port_type: "markdown",
  declared: false,
  path: `b/iter-${iter}/live/${name}.md`,
  files: [{ path: `b/iter-${iter}/live/${name}.md`, exists: true, size: 10, frontmatter: null }],
  schema_warnings: [],
  updated_at,
});

const nodeIO = (live: LiveArtifactIO[]): NodeIO => ({
  inputs: [],
  outputs: [{ port: "out", repeated: false, files: [], missing: true }],
  live,
});

const files = () => screen.getByTestId("chat-files");
const rows = () => within(files()).queryAllByTestId("chat-live-row");

beforeEach(() => {
  // CORE-490: reads are shared by version; a fixture changes a file under the same one.
  forgetArtifactReads();
  texts = { "b/iter-2/live/results.md": TABLE, "b/iter-2/live/progress.md": "# Progress\n\nStep 3/4." };
  io = {
    1: nodeIO([liveArtifact("notes", 1)]),
    2: nodeIO([liveArtifact("results", 2), liveArtifact("progress", 2)]),
  };
});

describe("the live artifacts in the Files", () => {
  it("are listed under the Outputs, with their count, type, path and time of the last write", async () => {
    render(<ChatFiles runId="r1" nodeId="b" iter={2} live={false} />);
    await waitFor(() => expect(rows()).toHaveLength(2));
    const sections = Array.from(files().querySelectorAll(".d-sec__title")).map((t) => t.textContent);
    expect(sections).toEqual(["Inputs", "Outputs", "Live artifacts"]);
    const [results, progress] = rows();
    await waitFor(() => expect(within(results).getByTestId("chat-live-type")).toHaveTextContent("component · table"));
    expect(within(progress).getByTestId("chat-live-type")).toHaveTextContent("markdown");
    // A narrow row ellipsizes the type last: its whole label stays in the chip's title.
    expect(within(results).getByTestId("chat-live-type")).toHaveAttribute("title", "component · table");
    expect(results).toHaveTextContent("b/iter-2/live/results.md");
    expect(within(results).getByTestId("chat-live-when")).toHaveTextContent(/^\d\d:\d\d$/);
    expect(within(results).getByRole("img", { name: "live" })).toBeInTheDocument();
  });

  it("are those of every iteration under « All »", async () => {
    render(<ChatFiles runId="r1" nodeId="b" iter={2} live={false} />);
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(screen.getByRole("radio", { name: "All" }));
    await waitFor(() => expect(rows().map((r) => r.getAttribute("data-live"))).toEqual(["notes", "results", "progress"]));
  });

  it("are each listed once under « All », a declared one not produced only while no iteration wrote it", async () => {
    const declared = (name: string, iter: number): LiveArtifactIO => ({ ...liveArtifact(name, iter), declared: true, files: [], updated_at: null });
    // The daemon answers an iteration 0 too, with the declared artifacts unwritten: the Files never ask it.
    io[0] = nodeIO([declared("results", 0), declared("progress", 0)]);
    io[1] = nodeIO([declared("results", 1), declared("summary", 1)]);
    io[2] = nodeIO([liveArtifact("results", 2), liveArtifact("progress", 2), declared("summary", 2)]);
    render(<ChatFiles runId="r1" nodeId="b" iter={2} live={false} />);
    await waitFor(() => expect(rows()).toHaveLength(3));
    fireEvent.click(screen.getByRole("radio", { name: "All" }));
    await waitFor(() =>
      expect(rows().map((r) => [r.getAttribute("data-live"), r.getAttribute("data-produced")])).toEqual([
        ["summary", "false"],
        ["results", "true"],
        ["progress", "true"],
      ]),
    );
    expect(within(files()).getByText("Live artifacts").closest(".d-sec")).toHaveTextContent("3");
  });

  it("are absent when the node wrote none", async () => {
    io = { 2: nodeIO([]) };
    render(<ChatFiles runId="r1" nodeId="b" iter={2} live={false} />);
    await screen.findByTestId("chat-file-expected");
    expect(screen.queryByTestId("chat-files-live")).toBeNull();
  });

  it("open in the enlarged panel on a click, which reads the file", async () => {
    render(<ChatFiles runId="r1" nodeId="b" iter={2} live={false} />);
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(within(rows()[1]).getByRole("button", { name: "Expand progress" }));
    const modal = await screen.findByTestId("artifact-modal");
    await waitFor(() => expect(modal).toHaveTextContent("Step 3/4."));
  });
});

describe("a write of a live artifact", () => {
  it("pulses its row once and sets its time, the others left still; opening it clears its fresh mark", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<ChatFiles runId="r1" nodeId="b" iter={2} live />);
      await waitFor(() => expect(rows()).toHaveLength(2));
      const row = (name: string) => rows().find((r) => r.getAttribute("data-live") === name)!;
      expect(row("progress")).not.toHaveAttribute("data-pulse");

      texts["b/iter-2/live/progress.md"] = "# Progress\n\nStep 4/4.";
      io[2] = nodeIO([liveArtifact("results", 2), liveArtifact("progress", 2, "2026-12-08T12:14:00Z")]);
      await act(async () => {
        await vi.advanceTimersByTimeAsync(4000);
      });
      await waitFor(() => expect(row("progress")).toHaveAttribute("data-pulse"));
      expect(row("progress")).toHaveAttribute("data-fresh");
      expect(row("results")).not.toHaveAttribute("data-pulse");
      expect(within(row("progress")).getByTestId("chat-live-when")).toHaveAttribute("dateTime", "2026-12-08T12:14:00Z");

      // Once: the animation over, the row settles until the next write.
      await act(async () => {
        await vi.advanceTimersByTimeAsync(1500);
      });
      expect(row("progress")).not.toHaveAttribute("data-pulse");

      fireEvent.click(within(row("progress")).getByTestId("chat-live-row-open"));
      expect(row("progress")).not.toHaveAttribute("data-fresh");
      const modal = await screen.findByTestId("artifact-modal");
      await waitFor(() => expect(modal).toHaveTextContent("Step 4/4."));
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps its fresh mark across a switch of scope, until opened", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<ChatFiles runId="r-fresh" nodeId="b" iter={2} live />);
      await waitFor(() => expect(rows()).toHaveLength(2));
      const row = (name: string) => rows().find((r) => r.getAttribute("data-live") === name)!;
      io[2] = nodeIO([liveArtifact("results", 2, "2026-12-08T12:15:00Z"), liveArtifact("progress", 2)]);
      await act(async () => {
        await vi.advanceTimersByTimeAsync(4000);
      });
      await waitFor(() => expect(row("results")).toHaveAttribute("data-fresh"));

      fireEvent.click(screen.getByRole("radio", { name: "All" }));
      await waitFor(() => expect(rows()).toHaveLength(3));
      fireEvent.click(screen.getByRole("radio", { name: "Current" }));
      await waitFor(() => expect(rows()).toHaveLength(2));
      expect(row("results")).toHaveAttribute("data-fresh");
      expect(row("results")).not.toHaveAttribute("data-pulse");
      expect(row("progress")).not.toHaveAttribute("data-fresh");

      fireEvent.click(within(row("results")).getByTestId("chat-live-row-open"));
      expect(row("results")).not.toHaveAttribute("data-fresh");
    } finally {
      vi.useRealTimers();
    }
  });
});
