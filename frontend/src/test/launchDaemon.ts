import type { AgentProfile } from "../shared/generated/AgentProfile";
import type { BranchList } from "../shared/generated/BranchList";
import type { BranchRef } from "../shared/generated/BranchRef";
import type { DeclaredVar } from "../shared/generated/DeclaredVar";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import type { Project } from "../workspace/model/project";
import { fakeDaemon, Status, type Asked } from "./daemon";

/**
 * The daemon the New Run form talks to: Projets, repositories with their branches, Pipelines,
 * settings and Droits, in memory. A repository not listed is not one.
 */

const setting = <T,>(effective: T) => ({ effective, source: "default", stored: null, env: null, default: effective });
export const SETTINGS = {
  default_auto_name: setting(true),
  default_harness: setting(null as string | null),
  default_harness_model: { effective: {}, stored: {} } as Record<"effective" | "stored", Record<string, string>>,
  default_sandbox: { ...setting("off"), reason: null as string | null },
  max_attachments_mb: setting(50),
  sandbox_docker: { available: true, reason: null as string | null, checked_at: "" },
  sandbox_profiles: [{ name: "full", virtual: true }, { name: "minimal", virtual: true }],
  home: "/home/me",
  skills: [],
};

export const local = (name: string, over: Partial<BranchRef> = {}): BranchRef => ({
  name, kind: "local", upstream: null, ahead: null, behind: null, head: false, last_commit_at: null, last_commit_subject: null, ...over,
});
export const remote = (name: string): BranchRef => local(name, { kind: "remote" });
export const pipeline = (id: string, over: Partial<PipelineListEntry> = {}): PipelineListEntry => ({
  id, name: id, scope: "instance", path: `/home/me/.pdo/pipelines/${id}.yaml`, node_count: 3, modified: null, variables: {}, prompt_required: true, validation: { kind: "all" }, ...over,
});
export const project = (id: string, name: string, members: string[], over: Partial<Project> = {}): Project =>
  ({ id, name, members, primary_repo: members[0], ...over }) as Project;
export const profile = (id: string, name: string, harness: string, model?: string): AgentProfile =>
  ({ id, name, harness, model, created_at: "", updated_at: "" });

/** A form's fields, those that carry JSON read, and each file as `name (type, size)`. */
function formOf(form: FormData): Record<string, unknown> {
  const fields: Record<string, unknown> = {};
  for (const [key, value] of form.entries()) {
    if (value instanceof File) fields[key] = [...((fields[key] as string[]) ?? []), `${value.name} (${value.type || "no type"}, ${value.size})`];
    else fields[key] = /^[[{]|^(true|false)$/.test(value) ? JSON.parse(value) : value;
  }
  return fields;
}

const NO_TIP = { local: null, ahead_of_local: null, last_commit_at: null, last_commit_subject: null };
type Repo = Partial<BranchList> | { refused: string };
export function launchDaemon(seed: {
  projects?: Project[];
  recent?: string[];
  repos?: Record<string, Repo>;
  pipelines?: PipelineListEntry[];
  profiles?: AgentProfile[];
  settings?: Partial<typeof SETTINGS>;
  env?: { instance?: DeclaredVar[]; projects?: Record<string, DeclaredVar[]> };
}) {
  const state = {
    projects: seed.projects ?? [],
    recent: seed.recent ?? [],
    repos: { ...seed.repos },
    pipelines: seed.pipelines ?? [pipeline("fix")],
    settings: { ...SETTINGS, ...seed.settings },
    /** The sentence of a refused operation, by `resource verb [project]`. */
    denied: {} as Record<string, string>,
    /** The body of each `POST /runs`; one sent as a form has its files listed under their field. */
    launched: [] as Record<string, unknown>[],
    /** What `POST /runs` waits for before it answers. */
    hold: undefined as Promise<unknown> | undefined,
  };
  const repoAt = (path: string) => state.repos[path.replace(/(.)\/+$/, "$1")] as Repo | undefined;
  const branches = ({ query, body }: Asked) => {
    const repo = repoAt(query.path ?? (body as { path?: string })?.path ?? "");
    if (!repo || "refused" in repo) return new Status(400, { error: "not a repository" });
    // As the daemon does: the branch the Projet fixes, else the default the repository declares.
    const fixed = query.fixed ? { default_source: { ...NO_TIP, name: query.fixed, kind: "fixed" as const } } : {};
    return { branches: [], last_fetch_at: null, fetch_error: null, default_source: null, ...repo, ...fixed };
  };
  const daemon = fakeDaemon({
    "GET /ext": [],
    "GET /projects": () => state.projects,
    "GET /pipelines": () => state.pipelines,
    "GET /repos/recent": () => state.recent,
    "GET /repos/validate": ({ query }: Asked) => {
      const repo = repoAt(query.path);
      return repo && !("refused" in repo) ? { valid: true } : { valid: false, error: repo && "refused" in repo ? repo.refused : "Not a git repository" };
    },
    "GET /repos/branches": branches,
    "POST /repos/fetch": branches,
    "GET /repos/remote": { remote: null },
    "GET /repos/clones": [],
    "POST /repos/provisioning/preview": { entries: [], rules: [], conflicts: [] },
    "GET /settings": () => state.settings,
    "GET /settings/agent-profiles": { profiles: seed.profiles ?? [] },
    "GET /settings/skills": { skills: [], folders: [], root_path: "" },
    "GET /settings/env": seed.env?.instance ?? [],
    "GET /projects/*/env": ({ path }: Asked) => seed.env?.projects?.[path.split("/")[2]] ?? [],
    "GET /actors/me/agent-default": { profile_id: null },
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { resource: string; verb: string | object; projects?: string[] }[] }).operations.map((q) => {
        const sentence = state.denied[[q.resource, typeof q.verb === "string" ? q.verb : Object.values(q.verb)[0], q.projects?.[0]].filter(Boolean).join(" ")];
        return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
      }),
    }),
    "POST /runs": async ({ body }: Asked) => {
      state.launched.push(body instanceof FormData ? formOf(body) : (body as Record<string, unknown>));
      await state.hold;
      return { run_id: "r-new" };
    },
    "GET /runs/*": ({ path }: Asked) => ({ run_id: path.split("/")[2], name: null, attributes: {} }),
  });
  return Object.assign(daemon, { state });
}
export type LaunchDaemon = ReturnType<typeof launchDaemon>;
