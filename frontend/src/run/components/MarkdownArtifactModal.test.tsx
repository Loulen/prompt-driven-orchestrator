import { render, screen, fireEvent, act, within } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

const fetchArtifactMock = vi.fn();
const fetchNodeIOMock = vi.fn();

vi.mock("../../settings/api/settings", () => ({
  fetchArtifact: (...args: unknown[]) => fetchArtifactMock(...args),
  artifactUrl: (runId: string, path: string) => `/runs/${runId}/artifact?path=${encodeURIComponent(path)}`,
}));
// The agentic profiles' API answers with the mock of `../../settings/api/settings` too.
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
// The run context's API answers with the mock of `../../settings/api/settings`.
vi.mock("../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../api/nodes", () => ({
  fetchNodeIO: (...args: unknown[]) => fetchNodeIOMock(...args),
}));

vi.mock("react-markdown", () => ({
  default: ({ children }: { children: string }) => <div>{children}</div>,
}));
vi.mock("remark-gfm", () => ({ default: () => null }));

import MarkdownArtifactModal from "./MarkdownArtifactModal";
import type { IterationInfo } from "../../shared/generated/IterationInfo";
import type { FileInfo } from "../api/nodes";
import { dismissTransientOverlays } from "../../lib/overlays";
import { clickBackdrop } from "../../test/clickBackdrop";

function makeFile(path: string, exists = true): FileInfo {
  return { path, exists, size: 0, frontmatter: null };
}

function makeIters(n: number): IterationInfo[] {
  return Array.from({ length: n }, (_, i) => ({
    iter: i + 1,
    status: i + 1 < n ? "completed" : "running",
    started_at: null,
    completed_at: null,
  }));
}

function ImageListModal({ names }: { names: string[] }) {
  return (
    <MarkdownArtifactModal
      runId="run-1"
      portName="diagrams"
      portType="image_list"
      source={{ kind: "static", files: names.map((name) => makeFile(`artifacts/node/iter-1/diagrams/${name}`)) }}
      onClose={() => {}}
    />
  );
}

describe("MarkdownArtifactModal", () => {
  beforeEach(() => {
    fetchArtifactMock.mockReset();
    fetchNodeIOMock.mockReset();
  });

  describe("static source", () => {
    it("renders single file without iter nav", () => {
      fetchArtifactMock.mockResolvedValue("# Hello");
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [makeFile("/path/out.md")] }}
          onClose={() => {}}
        />,
      );
      expect(screen.queryByTestId("iter-nav")).not.toBeInTheDocument();
    });
  });

  describe("a live artifact of a component (CORE-467)", () => {
    it("renders its openui block with the catalogue, not as text", async () => {
      fetchArtifactMock.mockResolvedValue('```openui\nroot = Table(["A"], [["x"]], "Cap")\n```');
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="results"
          source={{ kind: "static", files: [makeFile("/path/results.md")] }}
          onClose={() => {}}
        />,
      );
      expect(await screen.findByTestId("injected-table")).toBeInTheDocument();
      expect(screen.getByTestId("artifact-component")).toBeInTheDocument();
    });
  });

  describe("footer", () => {
    it("names the Run, then the node, the iteration, the kind and the size", async () => {
      fetchArtifactMock.mockResolvedValue("# Review");
      fetchNodeIOMock.mockResolvedValue({
        inputs: [],
        outputs: [{ port: "out", repeated: false, files: [{ ...makeFile("/iter-2/out.md"), size: 2048 }] }],
      });
      render(
        <MarkdownArtifactModal
          runId="run-1"
          runName="Add a product search"
          portName="out"
          source={{ kind: "iter-nav", nodeId: "reviewer", portKind: "output", iterations: makeIters(2), initialIter: 2 }}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
      expect(screen.getByTestId("artifact-meta")).toHaveTextContent(
        "Add a product search · reviewer · iter 2 · markdown · 2.0 kB",
      );
    });
  });

  describe("frontmatter", () => {
    it("shows the fields in the file's order, a list as its items", async () => {
      fetchArtifactMock.mockResolvedValue("---\nverdict: PASS\nreviewers: [alice, bob]\n---\n# Review");
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{
            kind: "static",
            files: [{ ...makeFile("/out.md"), frontmatter: { reviewers: ["alice", "bob"], verdict: "PASS" } }],
          }}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
      const strip = screen.getByTestId("artifact-frontmatter");
      expect([...strip.querySelectorAll("dt")].map((dt) => dt.textContent)).toEqual(["verdict", "reviewers"]);
      expect(strip).toHaveTextContent("alice, bob");
      expect(strip).not.toHaveTextContent('["alice"');
    });

    it("copies a value on click, opens a web address, and unfolds a cut value", async () => {
      const writeText = vi.fn().mockResolvedValue(undefined);
      Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
      const pr = "https://github.com/acme/app/compare/main...feature/a-long-branch";
      fetchArtifactMock.mockResolvedValue(`---\nverdict: PASS\nPR_link: ${pr}\n---\n# Review`);
      const wide = vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(500);
      const narrow = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [{ ...makeFile("/out.md"), frontmatter: { verdict: "PASS", PR_link: pr } }] }}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
      const strip = screen.getByTestId("artifact-frontmatter");
      await act(async () => {
        fireEvent.click(screen.getByText(pr));
      });
      expect(writeText).toHaveBeenCalledWith(pr);
      expect(screen.getByTestId("frontmatter-copied")).toHaveTextContent("Copied");
      expect(screen.getByTestId("frontmatter-open")).toHaveAttribute("href", pr);
      fireEvent.click(screen.getByTestId("frontmatter-toggle"));
      expect(strip).toHaveAttribute("data-expanded");
      fireEvent.click(screen.getByTestId("frontmatter-toggle"));
      expect(strip).not.toHaveAttribute("data-expanded");
      wide.mockRestore();
      narrow.mockRestore();
    });
  });

  describe("iter-nav source", () => {
    it("shows iter nav when multiple iterations exist", async () => {
      fetchArtifactMock.mockResolvedValue("# Iter 2 content");
      fetchNodeIOMock.mockResolvedValue({
        inputs: [],
        outputs: [
          {
            port: "out",
            repeated: false,
            files: [makeFile("/iter-2/out.md")],
          },
        ],
      });

      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{
            kind: "iter-nav",
            nodeId: "node-1",
            portKind: "output",
            iterations: makeIters(3),
            initialIter: 2,
          }}
          onClose={() => {}}
        />,
      );

      await act(async () => {});

      expect(screen.getByTestId("iter-nav")).toBeInTheDocument();
      expect(screen.getByText("iter 2 of 3")).toBeInTheDocument();
      expect(fetchNodeIOMock).toHaveBeenCalledWith("run-1", "node-1", 2);
    });

    it("fetches new iter when prev clicked", async () => {
      fetchArtifactMock.mockResolvedValue("# content");
      fetchNodeIOMock.mockImplementation(async (_run, _node, iter) => ({
        inputs: [],
        outputs: [
          {
            port: "out",
            repeated: false,
            files: [makeFile(`/iter-${iter}/out.md`)],
          },
        ],
      }));

      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{
            kind: "iter-nav",
            nodeId: "node-1",
            portKind: "output",
            iterations: makeIters(3),
            initialIter: 3,
          }}
          onClose={() => {}}
        />,
      );

      await act(async () => {});
      fetchNodeIOMock.mockClear();

      fireEvent.click(screen.getByTestId("iter-prev"));
      await act(async () => {});

      expect(fetchNodeIOMock).toHaveBeenCalledWith("run-1", "node-1", 2);
      expect(screen.getByText("iter 2 of 3")).toBeInTheDocument();
    });

    it("disables prev on first iter and next on last iter", async () => {
      fetchArtifactMock.mockResolvedValue("");
      fetchNodeIOMock.mockResolvedValue({
        inputs: [],
        outputs: [
          { port: "out", repeated: false, files: [makeFile("/x.md")] },
        ],
      });

      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{
            kind: "iter-nav",
            nodeId: "node-1",
            portKind: "output",
            iterations: makeIters(2),
            initialIter: 1,
          }}
          onClose={() => {}}
        />,
      );

      await act(async () => {});

      expect(screen.getByTestId("iter-prev")).toBeDisabled();
      expect(screen.getByTestId("iter-next")).not.toBeDisabled();

      fireEvent.click(screen.getByTestId("iter-next"));
      await act(async () => {});

      expect(screen.getByTestId("iter-prev")).not.toBeDisabled();
      expect(screen.getByTestId("iter-next")).toBeDisabled();
    });

    // #369: NodeDetailPanel polls node I/O and re-renders every tick. Before the
    // fix it rebuilt an equivalent-but-fresh `source` object each time, and the
    // modal keyed its fetch effect on that reference — so it re-fetched (and reset
    // file pagination + blanked the body, remounting the mermaid diagram) every
    // tick. The effect must instead key on the primitive nav fields, so a parent
    // re-render with an equivalent source triggers no new fetch.
    it("does not re-fetch when the parent re-renders with an equivalent source", async () => {
      fetchArtifactMock.mockResolvedValue("# content");
      fetchNodeIOMock.mockResolvedValue({
        inputs: [],
        outputs: [
          { port: "out", repeated: false, files: [makeFile("/iter-2/out.md")] },
        ],
      });

      // A fresh source object (new reference, incl. a new iterations array) with
      // identical field values — exactly what a poll-driven re-render produces.
      const makeSource = () =>
        ({
          kind: "iter-nav",
          nodeId: "node-1",
          portKind: "output",
          iterations: makeIters(3),
          initialIter: 2,
        }) as const;

      const { rerender } = render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={makeSource()}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
      expect(fetchNodeIOMock).toHaveBeenCalledTimes(1);

      fetchNodeIOMock.mockClear();
      rerender(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={makeSource()}
          onClose={() => {}}
        />,
      );
      await act(async () => {});

      expect(fetchNodeIOMock).not.toHaveBeenCalled();
      // The iter nav is still fully functional after the churn-free re-render.
      expect(screen.getByText("iter 2 of 3")).toBeInTheDocument();
    });

    it("does not show iter nav when only one iteration", async () => {
      fetchArtifactMock.mockResolvedValue("");
      fetchNodeIOMock.mockResolvedValue({
        inputs: [],
        outputs: [
          { port: "out", repeated: false, files: [makeFile("/x.md")] },
        ],
      });

      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{
            kind: "iter-nav",
            nodeId: "node-1",
            portKind: "output",
            iterations: makeIters(1),
            initialIter: 1,
          }}
          onClose={() => {}}
        />,
      );

      await act(async () => {});
      expect(screen.queryByTestId("iter-nav")).not.toBeInTheDocument();
    });
  });

  describe("image port rendering", () => {
    it("renders single image viewer for image port type", () => {
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="screenshot"
          portType="image"
          source={{ kind: "static", files: [makeFile("artifacts/node/iter-1/screenshot/capture.png")] }}
          onClose={() => {}}
        />,
      );
      expect(screen.getByTestId("image-viewer")).toBeInTheDocument();
      const img = screen.getByTestId("image-viewer-img");
      expect(img.getAttribute("src")).toContain("capture.png");
    });

    describe("image_list port", () => {
      const dir = "artifacts/node/iter-1/diagrams";

      /** The one image of the body is the file the header names. */
      function expectShown(name: string, counter: string) {
        const viewer = screen.getByTestId("image-viewer");
        const images = within(viewer).getAllByRole("img");
        expect(images).toHaveLength(1);
        expect(images[0].getAttribute("src")).toContain(name);
        expect(viewer).toHaveTextContent(name);
        const modal = screen.getByTestId("artifact-modal");
        expect(modal).toHaveTextContent(`${dir}/${name}`);
        expect(modal).toHaveTextContent(counter);
      }

      it("shows the one image the header names, and pages it", () => {
        render(<ImageListModal names={["a.png", "b.jpg", "c.png"]} />);
        expectShown("a.png", "file 1 of 3");
        fireEvent.click(screen.getByRole("button", { name: "Next file" }));
        expectShown("b.jpg", "file 2 of 3");
        fireEvent.keyDown(window, { key: "ArrowRight" });
        expectShown("c.png", "file 3 of 3");
        fireEvent.keyDown(window, { key: "ArrowLeft" });
        expectShown("b.jpg", "file 2 of 3");
      });

      // A reused <img> keeps the previous picture on screen until the next one has
      // loaded; a remounted button would drop the focus on each page.
      it("draws a new image on each file, in the button that keeps the focus", () => {
        render(<ImageListModal names={["a.png", "b.jpg"]} />);
        const image = screen.getByTestId("image-viewer-img");
        const opener = screen.getByRole("button", { name: "Open a.png" });
        opener.focus();
        fireEvent.keyDown(opener, { key: "ArrowRight" });
        expect(screen.getByTestId("image-viewer-img")).not.toBe(image);
        expect(screen.getByRole("button", { name: "Open b.jpg" })).toBe(opener);
        expect(document.activeElement).toBe(opener);
      });

      it("moves to the first image of the next iteration after the last file", async () => {
        fetchNodeIOMock.mockImplementation(async (_run, _node, iter) => ({
          inputs: [],
          outputs: [
            {
              port: "diagrams",
              repeated: false,
              files: ["a.png", "b.jpg"].map((name) => makeFile(`/iter-${iter}/${name}`)),
            },
          ],
        }));
        render(
          <MarkdownArtifactModal
            runId="run-1"
            portName="diagrams"
            portType="image_list"
            source={{ kind: "iter-nav", nodeId: "node-1", portKind: "output", iterations: makeIters(2), initialIter: 1 }}
            onClose={() => {}}
          />,
        );
        await act(async () => {});
        const shown = () => decodeURIComponent(screen.getByTestId("image-viewer-img").getAttribute("src") ?? "");

        fireEvent.keyDown(window, { key: "ArrowRight" });
        expect(shown()).toContain("/iter-1/b.jpg");
        fireEvent.keyDown(window, { key: "ArrowRight" });
        await act(async () => {});
        expect(shown()).toContain("/iter-2/a.png");
        expect(screen.getByText("iter 2 of 2")).toBeInTheDocument();
        expect(screen.getByTestId("artifact-modal")).toHaveTextContent("file 1 of 2");
      });
    });

    it("shows 'no image files' when no files exist", () => {
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="screenshot"
          portType="image"
          source={{ kind: "static", files: [makeFile("artifacts/x.png", false)] }}
          onClose={() => {}}
        />,
      );
      expect(screen.getByText("No image files yet.")).toBeInTheDocument();
    });

    it("renders markdown by default when portType is not set", () => {
      fetchArtifactMock.mockResolvedValue("# Hello");
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [makeFile("artifacts/out.md")] }}
          onClose={() => {}}
        />,
      );
      expect(screen.queryByTestId("image-viewer")).not.toBeInTheDocument();
    });
  });

  describe("Visionneuse", () => {
    it("opens the Visionneuse on the image of the list shown, with the whole list", () => {
      render(<ImageListModal names={["a.png", "b.jpg"]} />);
      fireEvent.click(screen.getByRole("button", { name: "Next file" }));

      expect(screen.queryByTestId("viewer")).not.toBeInTheDocument();
      fireEvent.click(screen.getByTestId("image-viewer-img"));

      expect(screen.getByTestId("viewer-image").getAttribute("src")).toContain("b.jpg");
      expect(screen.getByTestId("viewer-counter").textContent).toBe("2 of 2");
      fireEvent.keyDown(window, { key: "ArrowLeft" });
      expect(screen.getByTestId("viewer-image").getAttribute("src")).toContain("a.png");
    });

    it("closes back on the file of the list it was opened from, with its focus", () => {
      render(<ImageListModal names={["a.png", "b.jpg"]} />);
      fireEvent.click(screen.getByRole("button", { name: "Next file" }));

      const opener = screen.getByRole("button", { name: "Open b.jpg" });
      opener.focus();
      fireEvent.click(opener);
      fireEvent.keyDown(window, { key: "ArrowLeft" });
      fireEvent.keyDown(window, { key: "Escape" });

      expect(screen.queryByTestId("viewer")).not.toBeInTheDocument();
      expect(document.activeElement).toBe(opener);
      expect(opener).toHaveAccessibleName("Open b.jpg");
      expect(screen.getByTestId("artifact-modal")).toHaveTextContent("file 2 of 2");
    });

    it("gives the focus back to the single image that opened the Visionneuse", () => {
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="screenshot"
          portType="image"
          source={{ kind: "static", files: [makeFile("artifacts/node/iter-1/screenshot/capture.png")] }}
          onClose={() => {}}
        />,
      );

      const opener = screen.getByRole("button", { name: "Open capture.png" });
      opener.focus();
      fireEvent.click(opener);
      fireEvent.keyDown(window, { key: "Escape" });

      expect(document.activeElement).toBe(opener);
    });

    it("opens the Visionneuse when the single image viewer is clicked", () => {
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="screenshot"
          portType="image"
          source={{ kind: "static", files: [makeFile("artifacts/node/iter-1/screenshot/capture.png")] }}
          onClose={() => {}}
        />,
      );

      fireEvent.click(screen.getByTestId("image-viewer-img"));

      expect(screen.getByTestId("viewer")).toBeInTheDocument();
      expect(screen.getByTestId("viewer-image").getAttribute("src")).toContain(
        "capture.png",
      );
    });

    it("Escape closes the Visionneuse without closing the modal", () => {
      const onClose = vi.fn();
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="screenshot"
          portType="image"
          source={{ kind: "static", files: [makeFile("artifacts/node/iter-1/screenshot/capture.png")] }}
          onClose={onClose}
        />,
      );

      fireEvent.click(screen.getByTestId("image-viewer-img"));
      expect(screen.getByTestId("viewer")).toBeInTheDocument();

      fireEvent.keyDown(window, { key: "Escape" });

      expect(screen.queryByTestId("viewer")).not.toBeInTheDocument();
      // The underlying modal must stay open.
      expect(onClose).not.toHaveBeenCalled();
      expect(screen.getByTestId("image-viewer")).toBeInTheDocument();
    });

    it("Escape closes the modal when no Visionneuse is open", () => {
      const onClose = vi.fn();
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="screenshot"
          portType="image"
          source={{ kind: "static", files: [makeFile("artifacts/node/iter-1/screenshot/capture.png")] }}
          onClose={onClose}
        />,
      );

      fireEvent.keyDown(window, { key: "Escape" });
      expect(onClose).toHaveBeenCalledTimes(1);
    });
  });

  // #333 / ADR-0028: an html port renders its fetched text inside a sandboxed
  // iframe — NOT through react-markdown, and never with `allow-scripts`.
  describe("html port rendering", () => {
    it("renders a sandbox='' iframe whose srcDoc is the fetched text", async () => {
      const html =
        "<!doctype html><h1>Report</h1><script>window.__pdo_pwned=1</script>";
      fetchArtifactMock.mockResolvedValue(html);

      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="report"
          portType="html"
          source={{
            kind: "static",
            files: [makeFile("artifacts/node/iter-1/report/output.html")],
          }}
          onClose={() => {}}
        />,
      );

      const frame = await screen.findByTestId("html-artifact-frame");
      // The HTML flows through the `srcDoc` prop, never into the parent DOM.
      expect(frame.getAttribute("srcdoc")).toBe(html);
      // Empty allow-list: the attribute is present and literally empty.
      expect(frame.getAttribute("sandbox")).toBe("");
      // The non-negotiable security invariant: scripts are never allowed.
      expect(frame.getAttribute("sandbox")).not.toContain("allow-scripts");
      // The artifact is fetched as text (like markdown), not an image.
      expect(fetchArtifactMock).toHaveBeenCalledWith(
        "run-1",
        "artifacts/node/iter-1/report/output.html",
      );
      // It is not rendered as markdown or an image.
      expect(screen.queryByTestId("image-viewer")).not.toBeInTheDocument();
    });

    it("shows a placeholder (no iframe) when the html file does not exist", async () => {
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="report"
          portType="html"
          source={{
            kind: "static",
            files: [makeFile("artifacts/node/iter-1/report/output.html", false)],
          }}
          onClose={() => {}}
        />,
      );

      await act(async () => {});

      expect(screen.queryByTestId("html-artifact-frame")).not.toBeInTheDocument();
      expect(screen.getByText("File does not exist yet.")).toBeInTheDocument();
      // A non-existent file must never trigger a fetch.
      expect(fetchArtifactMock).not.toHaveBeenCalled();
    });
  });

  describe("backdrop", () => {
    it("stays open when a selection pressed in the body is released over the backdrop", async () => {
      const onClose = vi.fn();
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          testId="art-modal"
          source={{ kind: "static", files: [makeFile("/path/out.md")] }}
          onClose={onClose}
        />,
      );
      await act(async () => {});
      const scrim = screen.getByTestId("art-modal").parentElement!;
      fireEvent.pointerDown(screen.getByTestId("art-modal"));
      fireEvent.pointerUp(scrim);
      fireEvent.click(scrim);
      expect(onClose).not.toHaveBeenCalled();
      clickBackdrop(scrim);
      expect(onClose).toHaveBeenCalledTimes(1);
    });
  });

  /**
   * #825 — the modal's backdrop covers the window, so it blocks the app for as
   * long as it is up. It declares itself dismissable so that whoever needs the
   * app next can clear the stage: a guided tour starting on top of an artifact
   * viewer left open used to point at controls nobody could click.
   */
  describe("as a transient overlay", () => {
    it("closes itself when the app is asked for a clear stage", async () => {
      const onClose = vi.fn();
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [makeFile("/path/out.md")] }}
          onClose={onClose}
        />,
      );
      await act(async () => {});

      dismissTransientOverlays();

      expect(onClose).toHaveBeenCalledTimes(1);
    });

    it("stops answering once unmounted", async () => {
      const onClose = vi.fn();
      const view = render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [makeFile("/path/out.md")] }}
          onClose={onClose}
        />,
      );
      await act(async () => {});
      view.unmount();

      dismissTransientOverlays();

      expect(onClose).not.toHaveBeenCalled();
    });
  });

  describe("copy raw file (#41)", () => {
    function setClipboard(writeText: (text: string) => Promise<void>) {
      Object.defineProperty(navigator, "clipboard", {
        value: { writeText },
        configurable: true,
        writable: true,
      });
    }

    const RAW = "---\nknowledge_base_update: false\n---\n# Title\n\nbody";

    it("copies the displayed file's raw text, frontmatter included", async () => {
      const writeText = vi.fn().mockResolvedValue(undefined);
      setClipboard(writeText);
      fetchArtifactMock.mockResolvedValue(RAW);
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [makeFile("/path/out.md")] }}
          onClose={() => {}}
        />,
      );
      await act(async () => {});

      const btn = screen.getByRole("button", { name: "Copy raw file" });
      await act(async () => {
        fireEvent.click(btn);
      });
      expect(writeText).toHaveBeenCalledWith(RAW);
      expect(screen.getByText("Copied!")).toBeInTheDocument();
    });

    it("copies the iter navigated to, not the latest one", async () => {
      const writeText = vi.fn().mockResolvedValue(undefined);
      setClipboard(writeText);
      fetchArtifactMock.mockImplementation(async (_run, path: string) => `raw of ${path}`);
      fetchNodeIOMock.mockImplementation(async (_run, _node, iter) => ({
        inputs: [],
        outputs: [
          { port: "out", repeated: false, files: [makeFile(`/iter-${iter}/out.md`)] },
        ],
      }));
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{
            kind: "iter-nav",
            nodeId: "node-1",
            portKind: "output",
            iterations: makeIters(2),
            initialIter: 2,
          }}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
      fireEvent.click(screen.getByTestId("iter-prev"));
      await act(async () => {});
      expect(screen.getByText("iter 1 of 2")).toBeInTheDocument();

      await act(async () => {
        fireEvent.click(screen.getByTestId("artifact-copy"));
      });
      expect(writeText).toHaveBeenCalledWith("raw of /iter-1/out.md");
    });

    it("copies the html source of an html port", async () => {
      const writeText = vi.fn().mockResolvedValue(undefined);
      setClipboard(writeText);
      const html = "<!doctype html><h1>Report</h1>";
      fetchArtifactMock.mockResolvedValue(html);
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="report"
          portType="html"
          source={{ kind: "static", files: [makeFile("/path/report.html")] }}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
      await act(async () => {
        fireEvent.click(screen.getByTestId("artifact-copy"));
      });
      expect(writeText).toHaveBeenCalledWith(html);
    });

    it("has no copy button for an image port", () => {
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="shot"
          portType="image"
          source={{ kind: "static", files: [makeFile("/path/shot.png")] }}
          onClose={() => {}}
        />,
      );
      expect(screen.queryByTestId("artifact-copy")).not.toBeInTheDocument();
    });

    it("has no copy button for an inline source (changelog)", () => {
      render(
        <MarkdownArtifactModal
          runId=""
          portName="What's new"
          source={{ kind: "inline", content: "# 1.0.0" }}
          onClose={() => {}}
        />,
      );
      expect(screen.queryByTestId("artifact-copy")).not.toBeInTheDocument();
    });

    it("is disabled while the content loads and when it could not be loaded", async () => {
      fetchArtifactMock.mockRejectedValue(new Error("500"));
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [makeFile("/path/out.md")] }}
          onClose={() => {}}
        />,
      );
      expect(screen.getByTestId("artifact-copy")).toBeDisabled();
      await act(async () => {});
      expect(screen.getByText("Could not load content.")).toBeInTheDocument();
      expect(screen.getByTestId("artifact-copy")).toBeDisabled();
    });

    it("shows Copy failed (never Copied!) when writeText rejects", async () => {
      setClipboard(vi.fn().mockRejectedValue(new DOMException("NotAllowedError")));
      fetchArtifactMock.mockResolvedValue(RAW);
      render(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={{ kind: "static", files: [makeFile("/path/out.md")] }}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
      await act(async () => {
        fireEvent.click(screen.getByTestId("artifact-copy"));
      });
      expect(screen.getByText("Copy failed")).toBeInTheDocument();
      expect(screen.queryByText("Copied!")).not.toBeInTheDocument();
      expect(screen.getByTestId("artifact-copy")).toHaveAttribute("data-status", "failed");
    });
  });
});
