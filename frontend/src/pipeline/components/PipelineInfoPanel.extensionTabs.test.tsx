import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import type { RunState } from "../../shared/generated/RunState";
import type { ExtensionEntry } from "../../shared/generated/ExtensionEntry";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import type { TabProps } from "../../shared/extensions/contract";
import {
  resetExtensions,
  setBundleLoader,
  type BundleModule,
} from "../../shared/extensions/store";

// CORE-359: the tabs extensions add to Pipeline info of a template
// (`pipeline/detail`), after the core's; never on a Run, where `run/detail`
// keeps its own.

vi.mock("../../review/components/DiffTab", () => ({ default: () => null }));
vi.mock("../../session/components/TmuxTerminal", () => ({
  default: () => null,
}));
vi.mock("../../session/components/AssistantPanel", () => ({
  default: () => null,
}));

import PipelineInfoPanel from "./PipelineInfoPanel";
import type { EditorPipelineDef } from "../model/pipeline";
import { useEditStore } from "../store/editStore";

function extension(
  contributions: NonNullable<ExtensionEntry["ui"]>["contributions"],
): ExtensionEntry {
  return {
    id: "test",
    name: "Test extension",
    version: "0.0.0",
    ui: {
      bundle_url: "/ext/test/ui.js",
      react_major: 19,
      ui_module_major: null,
      locations: [],
      contributions,
      commands: [],
    },
  };
}

const PIPELINE_TAB = {
  location: "pipeline/detail",
  id: "feedback",
  label: "Feedback",
  type: "tab",
  component: "PipelineTab",
} as const;
const RUN_TAB = {
  location: "run/detail",
  id: "run-tab",
  label: "Run tab",
  type: "tab",
  component: "RunTab",
} as const;

const bundle: BundleModule = {
  PipelineTab: ({ entity, context }: TabProps) => (
    <p data-testid="pipeline-tab-body">
      {context.location} {entity.kind} {entity.id} · {entity.name} ·{" "}
      {entity.attributes["team"] ?? "-"}
    </p>
  ),
  RunTab: ({ entity }: TabProps) => (
    <p data-testid="run-tab-body">
      {entity.kind} {entity.id}
    </p>
  ),
};

function serve(extensions: ExtensionEntry[]) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) =>
      url === "/ext"
        ? new Response(JSON.stringify(extensions), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          })
        : new Response("not found", { status: 404 }),
    ),
  );
}

/** A row of the pipelines list: only its id, name and attributes matter here. */
function listed(
  id: string,
  attributes: Record<string, string>,
): PipelineListEntry {
  return {
    id,
    name: id,
    attributes,
  } as Partial<PipelineListEntry> as PipelineListEntry;
}

function pipeline(name: string): EditorPipelineDef {
  return { name, version: "1.0", variables: {}, nodes: [], edges: [] };
}

function makeRun(): RunState {
  return {
    loop_states: {},
    foreach_states: {},
    collection_states: {},
    switch_states: {},
    sandbox: "off",
    sessions_spawned: 0,
    run_id: "run-abc1234567",
    status: "completed",
    pipeline_name: "Test Pipeline",
    input: "do the thing",
    started_at: "2026-07-01T10:00:00.000Z",
    completed_at: "2026-07-01T10:05:00.000Z",
    nodes: {},
    edges: [],
    node_defs: [],
    start_node: undefined,
    end_node: undefined,
  };
}

function panel(props: {
  run?: RunState | null;
  id?: string | null;
  name?: string;
}) {
  return (
    <PipelineInfoPanel
      run={props.run ?? null}
      pipeline={pipeline(props.name ?? "grill-orchestrate")}
      onClose={() => {}}
      assistantId={
        props.run
          ? null
          : props.id === undefined
            ? "grill-orchestrate"
            : props.id
      }
    />
  );
}

function tabKeys() {
  return within(screen.getByTestId("pipeline-info-tabs"))
    .getAllByRole("tab")
    .map((t) => t.getAttribute("data-testid"));
}

beforeEach(() => {
  resetExtensions();
  setBundleLoader(async () => bundle);
  useEditStore.setState({
    pipelines: [
      listed("grill-orchestrate", { team: "core" }),
      listed("review-loop", {}),
    ],
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  resetExtensions();
  useEditStore.setState({ pipelines: [], openTabs: [], activeTabId: null });
});

describe("PipelineInfoPanel — the pipeline/detail tabs (CORE-359)", () => {
  it("adds a tab per contribution after the core's on a template, titled with its label", async () => {
    serve([extension([PIPELINE_TAB, RUN_TAB])]);
    render(panel({}));
    const tab = await screen.findByTestId("info-tab-ext-test:feedback");
    expect(tab).toHaveTextContent("Feedback");
    expect(tabKeys().at(-1)).toBe("info-tab-ext-test:feedback");
    expect(tabKeys().indexOf("info-tab-yaml")).toBeLessThan(
      tabKeys().indexOf("info-tab-ext-test:feedback"),
    );
    // The Run's tabs stay off a template.
    expect(
      screen.queryByTestId("info-tab-ext-test:run-tab"),
    ).not.toBeInTheDocument();
  });

  it("hands the tab the template as a pipeline entity, its id, name and attributes", async () => {
    serve([extension([PIPELINE_TAB])]);
    render(panel({}));
    fireEvent.click(await screen.findByTestId("info-tab-ext-test:feedback"));
    expect(await screen.findByTestId("pipeline-tab-body")).toHaveTextContent(
      "pipeline/detail pipeline grill-orchestrate · grill-orchestrate · core",
    );
  });

  it("follows the template when the panel switches to another one", async () => {
    serve([extension([PIPELINE_TAB])]);
    const { rerender } = render(panel({}));
    fireEvent.click(await screen.findByTestId("info-tab-ext-test:feedback"));
    expect(await screen.findByTestId("pipeline-tab-body")).toHaveTextContent(
      "grill-orchestrate",
    );
    rerender(panel({ id: "review-loop", name: "review-loop" }));
    expect(await screen.findByTestId("pipeline-tab-body")).toHaveTextContent(
      "pipeline/detail pipeline review-loop · review-loop · -",
    );
  });

  it("never shows them on a Run, where the run/detail tabs show instead", async () => {
    serve([extension([PIPELINE_TAB, RUN_TAB])]);
    render(panel({ run: makeRun() }));
    expect(
      await screen.findByTestId("info-tab-ext-test:run-tab"),
    ).toBeInTheDocument();
    expect(
      screen.queryByTestId("info-tab-ext-test:feedback"),
    ).not.toBeInTheDocument();
  });

  it("shows them on a version of the template, read only, as on its draft", async () => {
    serve([extension([PIPELINE_TAB])]);
    useEditStore.setState({
      openTabs: [
        {
          id: "v3",
          runId: null,
          version: {
            pipelineId: "grill-orchestrate",
            number: 3,
            title: "",
            author: null,
            savedAt: "2026-11-01T10:00:00Z",
          },
        },
      ] as never,
      activeTabId: "v3",
    });
    render(panel({ id: null }));
    fireEvent.click(await screen.findByTestId("info-tab-ext-test:feedback"));
    expect(await screen.findByTestId("pipeline-tab-body")).toHaveTextContent(
      "pipeline grill-orchestrate",
    );
  });

  it("goes back to the core's tab after a Run, rather than reopening the template's extension tab", async () => {
    serve([extension([PIPELINE_TAB, RUN_TAB])]);
    const { rerender } = render(panel({}));
    fireEvent.click(await screen.findByTestId("info-tab-ext-test:feedback"));
    expect(await screen.findByTestId("pipeline-tab-body")).toBeInTheDocument();
    rerender(panel({ run: makeRun() }));
    expect(
      await screen.findByTestId("info-tab-ext-test:run-tab"),
    ).toBeInTheDocument();
    rerender(panel({}));
    expect(
      await screen.findByTestId("info-tab-ext-test:feedback"),
    ).toHaveAttribute("aria-selected", "false");
    expect(screen.queryByTestId("pipeline-tab-body")).not.toBeInTheDocument();
  });

  it("adds no tab without a contribution", async () => {
    serve([extension([RUN_TAB])]);
    const { rerender } = render(panel({ run: makeRun() }));
    // The extension is loaded once its Run tab shows; the template then shows none.
    await screen.findByTestId("info-tab-ext-test:run-tab");
    rerender(panel({}));
    await act(async () => {});
    expect(tabKeys().filter((k) => k?.startsWith("info-tab-ext-"))).toEqual([]);
  });
});
