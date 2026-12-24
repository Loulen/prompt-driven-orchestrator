import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { EditorNodeDef } from "../../model/pipeline";
import type { InterfaceTemplate } from "../../../shared/generated/InterfaceTemplate";
import { ApiError } from "../../../shared/http/client";
import BehaviorSection from "./BehaviorSection";
import { templateSize } from "./interfaceTemplate";

const upload = vi.fn();
const download = vi.fn();
vi.mock("../../api/templates", async (original) => ({
  ...(await original<typeof import("../../api/templates")>()),
  uploadInterfaceTemplate: (...args: unknown[]) => upload(...args),
  downloadInterfaceTemplate: (...args: unknown[]) => download(...args),
}));

const SHA = "b".repeat(64);
const TEMPLATE: InterfaceTemplate = { file: "grilling.html", sha256: SHA, size: 51428 };

function agent(over: Partial<EditorNodeDef> = {}): EditorNodeDef {
  return {
    id: "grill", name: "Grill", type: "agent",
    inputs: [], outputs: [], interactive: true, view: { x: 0, y: 0 },
    ...over,
  };
}

function renderBehavior(node: EditorNodeDef, opts: { isScript?: boolean; inRun?: boolean } = {}) {
  const handleField = vi.fn();
  render(
    <BehaviorSection
      node={node}
      isScript={opts.isScript ?? false}
      handleField={handleField}
      pipelineId="flow"
      inRun={opts.inRun}
    />,
  );
  return handleField;
}

function pick(name: string, body = "<!doctype html><p>x</p>", type = "text/html") {
  const file = new File([body], name, { type });
  fireEvent.change(screen.getByTestId("node-template-file"), { target: { files: [file] } });
  return file;
}

describe("the Modèle d'interface of a node", () => {
  beforeEach(() => {
    upload.mockReset();
    download.mockReset();
  });

  it("offers the Template button on an interactive agent node only", () => {
    renderBehavior(agent({ interactive: false }));
    expect(screen.queryByTestId("node-template-button")).not.toBeInTheDocument();
  });

  it("never offers it on a script node", () => {
    renderBehavior(agent({ type: "script" }), { isScript: true });
    expect(screen.queryByTestId("node-template-button")).not.toBeInTheDocument();
  });

  it("shows the button alone, without the usage prompt, until a template is attached", () => {
    renderBehavior(agent());
    expect(screen.getByTestId("node-template-button")).toHaveTextContent("Template");
    expect(screen.queryByTestId("node-template-usage-prompt")).not.toBeInTheDocument();
  });

  it("uploads the picked page and writes the answer into the node", async () => {
    upload.mockResolvedValue(TEMPLATE);
    const handleField = renderBehavior(agent());
    const file = pick("grilling.html");
    await waitFor(() => expect(handleField).toHaveBeenCalledWith("interface_template", TEMPLATE));
    expect(upload).toHaveBeenCalledWith("flow", file);
  });

  it("names the daemon's refusal and leaves the node untouched", async () => {
    upload.mockRejectedValue(
      new ApiError("Unprocessable", {
        status: 422,
        body: { error: "template_not_html", message: "notes.txt is not an HTML file." },
      }),
    );
    const handleField = renderBehavior(agent());
    pick("notes.txt", "hello", "text/plain");
    const refusal = await screen.findByTestId("node-template-refusal");
    expect(refusal).toHaveTextContent("Not taken: notes.txt is not an HTML file.");
    expect(handleField).not.toHaveBeenCalled();
    fireEvent.click(within(refusal).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByTestId("node-template-refusal")).not.toBeInTheDocument();
  });

  it("refuses a page over 1 MB before sending it", () => {
    const handleField = renderBehavior(agent());
    pick("big.html", "x".repeat(1024 * 1024 + 1));
    expect(screen.getByTestId("node-template-refusal")).toHaveTextContent(
      "big.html weighs 1025 KB, more than the 1 MB a template may weigh.",
    );
    expect(upload).not.toHaveBeenCalled();
    expect(handleField).not.toHaveBeenCalled();
  });

  it("shows the template's chip and its usage prompt, folded to a preview", () => {
    renderBehavior(agent({ interface_template: { ...TEMPLATE, prompt: "Start from it." } }));
    const chip = screen.getByTestId("node-template-chip");
    expect(chip).toHaveTextContent("grilling.html");
    expect(chip).toHaveTextContent(templateSize(TEMPLATE.size));
    const field = screen.getByTestId("node-template-usage-prompt");
    expect(field).toHaveTextContent("Template usage prompt");
    expect(field).toHaveTextContent("Start from it.");
    expect(within(field).queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("writes the usage prompt, and drops it once emptied", async () => {
    const handleField = renderBehavior(agent({ interface_template: { ...TEMPLATE, prompt: "x" } }));
    fireEvent.click(screen.getByLabelText("Edit template usage prompt"));
    const area = screen.getByRole("textbox", { name: "Template usage prompt" });
    fireEvent.change(area, { target: { value: "Fill the data block." } });
    expect(handleField).toHaveBeenLastCalledWith("interface_template", {
      ...TEMPLATE, prompt: "Fill the data block.",
    });
    fireEvent.change(area, { target: { value: "   " } });
    expect(handleField).toHaveBeenLastCalledWith("interface_template", TEMPLATE);
  });

  it("removes the template from its menu, which takes the field away", async () => {
    const user = userEvent.setup();
    const handleField = renderBehavior(agent({ interface_template: TEMPLATE }));
    await user.click(screen.getByTestId("node-template-menu"));
    await user.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Remove" }));
    expect(handleField).toHaveBeenCalledWith("interface_template", undefined);
  });

  it("downloads the template from its menu", async () => {
    const user = userEvent.setup();
    download.mockResolvedValue(undefined);
    renderBehavior(agent({ interface_template: TEMPLATE }));
    await user.click(screen.getByTestId("node-template-menu"));
    await user.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Download" }));
    expect(download).toHaveBeenCalledWith("flow", TEMPLATE);
  });

  it("keeps the usage prompt when the template is replaced", async () => {
    const next = { file: "v2.html", sha256: "c".repeat(64), size: 10 };
    upload.mockResolvedValue(next);
    const handleField = renderBehavior(agent({ interface_template: { ...TEMPLATE, prompt: "Keep me." } }));
    pick("v2.html");
    await waitFor(() =>
      expect(handleField).toHaveBeenCalledWith("interface_template", { ...next, prompt: "Keep me." }),
    );
  });

  it("keeps the template on a node that stops being interactive, hidden", () => {
    renderBehavior(agent({ interactive: false, interface_template: TEMPLATE }));
    expect(screen.queryByTestId("node-template-chip")).not.toBeInTheDocument();
    expect(screen.queryByTestId("node-template-usage-prompt")).not.toBeInTheDocument();
  });

  it("is read only in a Run: a lock, no menu, the prompt shown not edited", () => {
    renderBehavior(agent({ interface_template: { ...TEMPLATE, prompt: "Frozen." } }), { inRun: true });
    expect(screen.getByTestId("node-template-frozen")).toBeInTheDocument();
    expect(screen.queryByTestId("node-template-menu")).not.toBeInTheDocument();
    fireEvent.click(screen.getByLabelText("Show template usage prompt"));
    expect(screen.getByRole("textbox", { name: "Template usage prompt" })).toHaveAttribute("readonly");
  });

  it("disables the Template button in a Run", () => {
    renderBehavior(agent(), { inRun: true });
    expect(screen.getByTestId("node-template-button")).toBeDisabled();
  });
});
