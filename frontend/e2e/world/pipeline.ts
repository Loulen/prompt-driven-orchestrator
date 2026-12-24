import fs from "node:fs";
import path from "node:path";

// A pipeline file written in a few lines: the nodes, then the wires between them.

type Port = string | { name: string; [key: string]: unknown };
interface Node {
  /** Its role prompt; an ````act block in it is what the fake agent plays (agent/claude.mjs). */
  prompt?: string;
  script?: string;
  in?: Port[];
  out?: Port[];
  at?: [number, number];
  [key: string]: unknown;
}
/** `"Planner.plan -> Coder.task"`, or with a condition. */
type Wire = string | { wire: string; when?: unknown; else?: boolean; [key: string]: unknown };

export interface PipelineSpec {
  nodes: Record<string, Node>;
  wires: Wire[];
  loops?: unknown[];
  [key: string]: unknown;
}

const port = (p: Port) => (typeof p === "string" ? { name: p } : p);

/** The YAML of the pipeline `name`: JSON, which every YAML reader takes. Start and End are added. */
export function pipelineYaml(name: string, { nodes, wires, ...rest }: PipelineSpec): string {
  const column = 260;
  const cards = Object.entries(nodes).map(([id, node], i) => {
    const { script, in: inputs = ["task"], out = ["result"], at, ...more } = node;
    delete more.prompt;
    return {
      id,
      name: id,
      type: script === undefined ? "agent" : "script",
      isolated_worktree: false,
      inputs: inputs.map(port),
      outputs: out.map(port),
      view: { x: at?.[0] ?? (i + 1) * column, y: at?.[1] ?? 160 },
      ...more,
    };
  });
  const end = (text: string) => {
    const [node, output] = text.trim().split(".");
    return { node, port: output ?? (node === "start" ? "user_prompt" : "result") };
  };
  return JSON.stringify(
    {
      name,
      version: "1.0",
      nodes: [
        { id: "start", name: "Start", type: "start", outputs: [{ name: "user_prompt" }], view: { x: 0, y: 160 } },
        ...cards,
        { id: "end", name: "End", type: "end", inputs: [{ name: "result" }], view: { x: (cards.length + 1) * column, y: 160 } },
      ],
      edges: wires.map((w) => {
        const { wire, ...more } = typeof w === "string" ? { wire: w } : w;
        const [source, target] = wire.split("->");
        return { source: end(source), target: end(target), ...more };
      }),
      ...rest,
    },
    null,
    2,
  );
}

/** The file PDO exports for someone else to import: the pipeline and its prompts together. */
export function pipelineDocument(name: string, spec: PipelineSpec): string {
  const prompts = Object.fromEntries(Object.entries(spec.nodes).map(([node, { prompt, script }]) => [node, script ?? prompt ?? ""]));
  return JSON.stringify({ pdo_pipeline: 1, pipeline: JSON.parse(pipelineYaml(name, spec)), prompts }, null, 2);
}

/** Puts a pipeline in the instance's library, as a file dropped there by its user. */
export function writePipeline(home: string, id: string, spec: PipelineSpec): void {
  const dir = path.join(home, ".pdo", "pipelines");
  fs.mkdirSync(path.join(dir, `${id}.prompts`), { recursive: true });
  for (const [node, { prompt, script }] of Object.entries(spec.nodes)) {
    fs.writeFileSync(path.join(dir, `${id}.prompts`, `${node}.md`), script ?? prompt ?? "");
  }
  fs.writeFileSync(path.join(dir, `${id}.yaml`), pipelineYaml(id, spec));
}
