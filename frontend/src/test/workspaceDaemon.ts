import { vi } from "vitest";
import type { BranchRef } from "../shared/generated/BranchRef";
import type { CloneJob } from "../shared/generated/CloneJob";
import type { DeclaredVar } from "../shared/generated/DeclaredVar";
import type { ProvisioningRules } from "../shared/generated/ProvisioningRules";
import type { Project } from "../workspace/model/project";

/**
 * A daemon in memory behind `fetch`, for the scenarios of the workspace screens:
 * they cross the real API clients and stores, and read what was sent.
 */

export interface Sent {
  method: string;
  path: string;
  query: Record<string, string>;
  body: unknown;
}
type Answer = unknown | ((sent: Sent) => unknown);

/** A refusal of the daemon: its status and its body. */
export class Refusal {
  readonly status: number;
  readonly body: unknown;
  constructor(status: number, body: unknown) {
    this.status = status;
    this.body = body;
  }
}
export const refuse = (sentence: string, status = 409) => new Refusal(status, { message: sentence });
/** A gesture the caller has no right to: the daemon's sentence is for a person, its reason is not. */
export const forbid = (sentence: string) => new Refusal(403, { error: "operation_refused", reason: "a technical reason", sentence });

/** An answer that waits: `release` lets it go. */
export function held<T>(value: T) {
  let release!: () => void;
  const gate = new Promise<void>((resolve) => (release = resolve));
  return { answer: () => gate.then(() => value), release };
}

export const branch = (name: string, over: Partial<BranchRef> = {}): BranchRef => ({
  name,
  kind: "local",
  upstream: null,
  ahead: null,
  behind: null,
  head: false,
  last_commit_at: null,
  last_commit_subject: null,
  ...over,
});
export const remoteBranch = (name: string, over: Partial<BranchRef> = {}) => branch(name, { kind: "remote", ...over });
export const tracking = (name: string, ahead: number | null, behind: number | null, over: Partial<BranchRef> = {}) =>
  branch(name, { upstream: `origin/${name}`, ahead, behind, ...over });

const NO_RULES: ProvisioningRules = { copy: [], hardlink: [], symlink: [] };

export function workspaceDaemon(seed: { projects?: Project[]; recent?: string[]; clones?: CloneJob[] } = {}) {
  const state = {
    projects: structuredClone(seed.projects ?? []),
    recent: seed.recent ?? [],
    clones: seed.clones ?? [],
    env: { instance: [] as DeclaredVar[], project: {} as Record<string, DeclaredVar[]> },
    provisioning: { instance: NO_RULES, project: {} as Record<string, ProvisioningRules> },
    /** The sentence of a refused operation, by `resource verb [project]`. */
    denied: {} as Record<string, string>,
  };
  const sent: Sent[] = [];
  const answers = new Map<string, Answer>();
  /** The routes of a scenario's own area: `undefined` leaves the request to the workspace's. */
  let area: (sent: Sent) => unknown = () => undefined;

  const project = (path: string) => {
    const found = state.projects.find((p) => p.id === path.split("/")[2]);
    if (!found) throw new Error(`no project behind ${path}`);
    return found;
  };
  const stored = (vars: DeclaredVar[]) => vars.map((v) => (v.secret ? { ...v, value: null } : v));

  function route({ method, path, query, body }: Sent): unknown {
    const b = body as Record<string, unknown>;
    const at = `${method} ${path.replace(/^\/projects\/[^/]+/, "/projects/:id").replace(/^\/repos\/clones\/.+/, "/repos/clones/:id")}`;
    switch (at) {
      case "POST /authorize":
        return {
          decisions: (b.operations as { resource: string; verb: string | { action: string }; target?: string; projects?: string[] }[]).map((q) => {
            const on = q.target ?? q.projects?.[0];
            const sentence = state.denied[[q.resource, typeof q.verb === "string" ? q.verb : q.verb.action, on].filter(Boolean).join(" ")];
            return sentence ? { decision: "deny", reason: "no", sentence } : { decision: "allow" };
          }),
        };
      case "GET /projects":
        return state.projects;
      case "POST /projects": {
        const made = { id: "p9", members: [], ...b } as unknown as Project;
        state.projects.push(made);
        return made;
      }
      case "PATCH /projects/:id":
        return Object.assign(project(path), b);
      case "DELETE /projects/:id":
        state.projects = state.projects.filter((p) => p !== project(path));
        return null;
      case "POST /projects/:id/members":
        project(path).members.push(b.path as string);
        return project(path);
      case "DELETE /projects/:id/members":
        project(path).members = project(path).members.filter((m) => m !== b.path);
        return project(path);
      case "PATCH /projects/:id/members": {
        const p = project(path);
        const repo = b.path as string;
        if ("source_branch" in b) {
          p.source_branches = (p.source_branches ?? []).filter((s) => s.path !== repo);
          if (b.source_branch) p.source_branches.push({ path: repo, branch: b.source_branch as string });
        } else if (b.role === "primary") p.primary_repo = repo;
        else {
          p.included = (p.included ?? []).filter((r) => r.path !== repo);
          if (b.role !== "not_included") p.included.push({ path: repo, read_only: b.role === "included_read_only" });
        }
        return p;
      }
      case "GET /settings/env":
        return stored(state.env.instance);
      case "PUT /settings/env":
        return stored((state.env.instance = body as DeclaredVar[]));
      case "GET /projects/:id/env":
        return stored(state.env.project[project(path).id] ?? []);
      case "PUT /projects/:id/env":
        return stored((state.env.project[project(path).id] = body as DeclaredVar[]));
      case "GET /settings/provisioning":
        return state.provisioning.instance;
      case "PUT /settings/provisioning":
        return (state.provisioning.instance = body as ProvisioningRules);
      case "GET /projects/:id/provisioning":
        return state.provisioning.project[project(path).id] ?? NO_RULES;
      case "PUT /projects/:id/provisioning":
        return (state.provisioning.project[project(path).id] = body as ProvisioningRules);
      case "POST /repos/provisioning/preview":
        return { entries: [], rules: [], conflicts: [] };
      case "GET /repos/recent":
        return state.recent;
      case "GET /repos/validate":
        return { valid: true };
      case "GET /repos/remote":
        return { remote: null };
      case "GET /repos/branches":
      case "POST /repos/fetch":
        return { branches: [], last_fetch_at: null, fetch_error: null };
      case "GET /repos/clones":
        return state.clones;
      case "DELETE /repos/clones/:id":
        state.clones = state.clones.filter((job) => !path.endsWith(job.id));
        return null;
      case "GET /settings":
        return {
          harness_descriptors: {
            path: null,
            names: ["claude", "opencode"],
            harnesses: ["claude", "opencode"].map((name) => ({ name, source: "builtin", installed: true })),
            rejected: [],
            reason: null,
          },
        };
      default:
        return new Refusal(404, { message: `no route ${at} ${JSON.stringify(query)}` });
    }
  }

  vi.stubGlobal("fetch", async (url: string, init: RequestInit = {}) => {
    const { pathname, searchParams } = new URL(url, "http://daemon");
    const request: Sent = {
      method: init.method ?? "GET",
      path: decodeURIComponent(pathname),
      query: Object.fromEntries(searchParams),
      body: typeof init.body === "string" ? JSON.parse(init.body) : undefined,
    };
    sent.push(request);
    const own = answers.get(`${request.method} ${request.path}`);
    const routed = () => {
      const answer = area(request);
      return answer === undefined ? route(request) : answer;
    };
    const answer = await (own === undefined ? routed() : typeof own === "function" ? own(request) : own);
    // A text (a log) goes as it is.
    if (answer instanceof Response) return answer.clone();
    const [status, body] = answer instanceof Refusal ? [answer.status, answer.body] : [200, answer];
    return new Response(JSON.stringify(body ?? null), { status });
  });

  const line = ({ method, path, query, body }: Sent) =>
    [method, path, Object.keys(query).length ? JSON.stringify(query) : "", body === undefined ? "" : JSON.stringify(body)]
      .filter(Boolean)
      .join(" ");

  return {
    state,
    /** Adds an area's own routes in front of the workspace's (`undefined`: not one of them). */
    serve(routes: (sent: Sent) => unknown) {
      area = routes;
    },
    /** Answers `METHOD /path` with a value, a Refusal, or what the function returns. */
    on(at: string, answer: Answer) {
      answers.set(at, answer);
    },
    /** What was sent since the last call, one line each; `only` keeps the matching ones. */
    sent(only: RegExp = /^(?!GET|POST \/(authorize|repos\/(fetch|provisioning\/preview)))/) {
      return sent.splice(0).map(line).filter((l) => only.test(l));
    },
  };
}
export type WorkspaceDaemon = ReturnType<typeof workspaceDaemon>;
