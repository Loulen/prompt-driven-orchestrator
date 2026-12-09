/**
 * CORE-482, CORE-490: a live artifact carrying a component, in the Mode Chat's thread. A rewrite poses its
 * form afresh; text among components keeps its margin inside the frame.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { forgetArtifactReads } from "../../store/useArtifactText";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import { InjectedReplyContext } from "./injected/replyContext";

let artifactText = "";
vi.mock("../../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchArtifact: async () => artifactText,
}));

const { default: LiveComponent } = await import("./LiveComponent");

// CORE-490: reads are shared by version; a fixture changes a file under the same one.
beforeEach(() => forgetArtifactReads());

const FORM = '```openui\nroot = Form([{name: "env", label: "Environment", type: "choice", options: ["staging","prod"]}], "Deploy")\n```';

const artifact = (updated_at: string): LiveArtifactIO => ({
  name: "deploy",
  port_type: "markdown",
  declared: false,
  path: "b/iter-1/live/deploy.md",
  files: [{ path: "b/iter-1/live/deploy.md", exists: true, size: 10, frontmatter: null }],
  schema_warnings: [],
  updated_at,
});

describe("a live artifact's form", () => {
  it("is posed afresh when the agent writes the artifact again, though sent from here", async () => {
    artifactText = FORM;
    const send = vi.fn(async () => null);
    const at = (updated: string) => (
      <InjectedReplyContext.Provider value={{ send, answer: null }}>
        <LiveComponent runId="r1" artifact={artifact(updated)} onExpand={() => {}} />
      </InjectedReplyContext.Provider>
    );
    const { rerender } = render(at("2026-01-01T00:00:00Z"));
    fireEvent.change(await screen.findByLabelText(/Environment/), { target: { value: "prod" } });
    fireEvent.click(screen.getByTestId("injected-form-submit"));
    await waitFor(() => expect(screen.getByTestId("injected-form")).toHaveAttribute("data-state", "sent"));
    rerender(at("2026-01-01T00:05:00Z"));
    await waitFor(() => expect(screen.getByTestId("injected-form")).not.toHaveAttribute("data-state"));
    expect(screen.getByLabelText(/Environment/)).toHaveValue("");
  });
});

describe("a live artifact mixing text and components", () => {
  it("keeps its text off the frame's edge", async () => {
    artifactText = `Some context.\n\n${FORM}`;
    render(<LiveComponent runId="r1" artifact={artifact("2026-01-01T00:00:00Z")} onExpand={() => {}} />);
    const preview = await screen.findByTestId("chat-live-artifact");
    await within(preview).findByTestId("injected-form");
    expect(within(preview).getByText("Some context.").closest(".chat-art__mixed")).not.toBeNull();
  });
});

describe("Expand on a live artifact of one component", () => {
  it("hands its kind and caption to the enlarged panel", async () => {
    artifactText = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';
    const onExpand = vi.fn();
    render(<LiveComponent runId="r1" artifact={artifact("2026-01-01T00:00:00Z")} onExpand={onExpand} />);
    const preview = await screen.findByTestId("chat-live-artifact");
    await within(preview).findByTestId("injected-table");
    fireEvent.click(within(preview).getByTestId("chat-live-expand"));
    expect(onExpand).toHaveBeenCalledWith(
      expect.objectContaining({ artifact: expect.objectContaining({ name: "deploy" }), title: "Results", head: { kind: "Table", title: "Results" } }),
    );
  });
});

describe("a live artifact with no component (CORE-490)", () => {
  it("draws nothing in the thread: the Files list it", async () => {
    artifactText = "# Progress\n\nStep 3/4.";
    const { container } = render(<LiveComponent runId="r1" artifact={artifact("2026-01-01T00:00:00Z")} onExpand={() => {}} />);
    await new Promise((r) => setTimeout(r, 0));
    expect(container).toBeEmptyDOMElement();
  });

  it("draws nothing for another type", () => {
    const image = { ...artifact("2026-01-01T00:00:00Z"), port_type: "image" as const };
    const { container } = render(<LiveComponent runId="r1" artifact={image} onExpand={() => {}} />);
    expect(container).toBeEmptyDOMElement();
  });
});
