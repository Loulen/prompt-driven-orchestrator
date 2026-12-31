/** PROTOTYPE CORE-771 (throwaway): a daemon in memory, behind `fetch`. */
import { create } from "zustand";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { isLiveRun } from "../run/model/runStatus";
import { announceArchivedRunsChanged } from "../run/store/runsList/useArchivedRuns";

export const PROJECTS = [
  { id: "p1", name: "Storefront", members: ["/work/storefront"] },
  { id: "p2", name: "Warehouse", members: ["/work/warehouse"] },
  { id: "p3", name: "Website docs", members: ["/work/website-docs"] },
];
const T0 = Date.now();
const ago = (min: number) => new Date(T0 - min * 60_000).toISOString();
let n = 0;
function run(key: string, name: string, status: RunListEntry["status"], min: number, more: Partial<RunListEntry> & { p?: string } = {}): RunListEntry {
  const { p = "p1", ...rest } = more;
  const live = isLiveRun(status);
  const st = (i: number) =>
    !live && status !== "failed" ? "completed" : i < 2 ? "completed" : i === 2 ? (status === "failed" ? "failed" : status === "awaiting_user" ? "awaiting_user" : "running") : "pending";
  n += 1;
  return {
    run_id: `20261230-1${String(n).padStart(5, "0")}-${key}`,
    name, status, stalled: false,
    pipeline_name: ["implement", "bugfix", "grill-orchestrate"][n % 3],
    started_at: ago(min + 35), last_activity_at: ago(min), ...(live ? {} : { completed_at: ago(min) }),
    effective_repo: PROJECTS.find((x) => x.id === p)!.members[0], project_id: p,
    nodes: ["Plan", "Code", "Test", "Review"].map((name, i) => ({ id: name, name, status: st(i) })) as RunListEntry["nodes"],
    ...rest,
  } as RunListEntry;
}
export const COST = new Map<string, number>();
function dataset(): RunListEntry[] {
  n = 0;
  const redesign = run("a2redes", "Redesign the product page", "completed", 52);
  const payments = run("a5payme", "Migrate payments to v3", "completed", 95);
  const search = run("a8searc", "Search across the catalogue", "running", 1);
  const list = [
    run("a1guest", "Add guest checkout", "completed", 12),
    search,
    run("a8chil1", "Index the catalogue", "completed", 20, { parent_run_id: search.run_id }),
    run("a8chil2", "Search page", "completed", 14, { parent_run_id: search.run_id }),
    redesign,
    run("a3galle", "Photo gallery", "completed", 60, { parent_run_id: redesign.run_id }),
    run("a4revie", "Customer reviews block", "failed", 66, { parent_run_id: redesign.run_id }),
    run("a6flaky", "Fix the flaky cart test", "failed", 75),
    payments,
    run("a5chil1", "Move the webhooks", "running", 2, { parent_run_id: payments.run_id }),
    run("a5chil2", "Replay failed payments", "awaiting_user", 6, { parent_run_id: payments.run_id }),
    run("a9image", "Compress the images", "completed", 180),
    run("b0coupo", "Coupon codes", "halted", 240),
    run("b1empty", "Empty cart message", "completed", 300),
    run("c1invoi", "Packing slip in PDF", "completed", 45, { p: "p2" }),
    run("c2vatra", "Low stock alerts", "awaiting_user", 9, { p: "p2" }),
    run("c3dunni", "Late delivery reminders", "completed", 130, { p: "p2" }),
    run("c4expor", "Export the inventory", "completed", 410, { p: "p2" }),
    run("d1insta", "Installation guide", "completed", 150, { p: "p3" }),
    run("d2broke", "Broken links", "completed", 260, { p: "p3" }),
    run("d3sideb", "Sidebar order", "skipped", 500, { p: "p3" }),
  ];
  list.forEach((r, i) => COST.set(r.run_id, 0.4 + ((i * 37) % 90) / 10));
  return list;
}
function archivedSet(): RunListEntry[] {
  return ["Upgrade the framework", "Cookie banner", "Home page banner", "Password reset", "Sitemap"].map((name, i) => ({
    ...run(`z${i}archi`, name, "archived", 1500 + i * 900),
    archived_from: "completed" as const, archived_at: ago(1400 + i * 900),
  }));
}

export const useFake = create<{ runs: RunListEntry[]; archived: RunListEntry[] }>(() => ({ runs: dataset(), archived: archivedSet() }));
/** Settings of the demo: how long an archive takes, which Run loses its work, which one fails. */
export const fake = { slow: false, hint: 1, loses: null as string | null, fails: null as string | null };
export function resetFake() {
  useFake.setState({ runs: dataset(), archived: archivedSet() });
  announceArchivedRunsChanged();
}
export const idOf = (key: string) => useFake.getState().runs.find((r) => r.run_id.endsWith(key))?.run_id ?? key;

const json = (body: unknown, status = 200, headers: Record<string, string> = {}) =>
  new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", ...headers } });
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

function lossOf(ids: string[]) {
  return fake.loses && ids.some((id) => id.endsWith(fake.loses!))
    ? [{
        run_id: ids.find((id) => id.endsWith(fake.loses!)),
        repos: [{
          repo: "/work/storefront", reason: "not_integrated",
          commits: [{ sha: "7c1e09ab42", subject: "Apply the coupon before VAT" }, { sha: "e52d7710fa", subject: "Refuse an expired coupon" }],
          files: ["src/cart/coupon.test.ts"],
        }],
      }]
    : [];
}

async function command(id: string, body: { kind: string; dry_run?: boolean; force?: boolean }): Promise<Response> {
  const { runs } = useFake.getState();
  const below = (x: string): RunListEntry[] => runs.filter((r) => r.parent_run_id === x).flatMap((r) => [r, ...below(r.run_id)]);
  const kids = below(id);
  const ids = [id, ...kids.map((k) => k.run_id)];
  if (body.kind !== "cleanup_run") { await wait(300); return json({ ok: true }); }
  const lost = lossOf(ids);
  if (body.dry_run) { await wait(350); return json({ retained: lost.length === 0, runs: lost }); }
  await wait(fake.slow ? Math.max(1600, 10_000 / Math.max(1, fake.hint)) : fake.hint > 1 ? 260 : 450);
  if (!useFake.getState().runs.some((r) => r.run_id === id)) return json({ error: "run is already archived" }, 409);
  if (kids.some((k) => isLiveRun(k.status))) return json({ error: "a child run is still live" }, 409);
  if (fake.fails && id.endsWith(fake.fails)) return json({ error: "the worktree is locked by another process" }, 500);
  if (lost.length && !body.force) return json({ error: "work_not_retained", runs: lost }, 409);
  const gone = new Set(ids);
  useFake.setState((s) => ({
    runs: s.runs.filter((r) => !gone.has(r.run_id)),
    archived: [
      ...s.runs.filter((r) => gone.has(r.run_id)).map((r) => ({
        ...r, status: "archived" as const, archived_from: r.status, archived_at: new Date().toISOString(),
      })),
      ...s.archived,
    ],
  }));
  announceArchivedRunsChanged();
  return json({ ok: true });
}

const real = window.fetch.bind(window);
window.fetch = async (input, init) => {
  const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
  if (/\.(js|css|svg|woff2?|json|map)$/.test(url.pathname)) return real(input, init);
  const path = url.pathname;
  const body = typeof init?.body === "string" ? JSON.parse(init.body) : {};
  if (path === "/authorize") return json({ decisions: body.operations.map(() => ({ decision: "allow" })) });
  if (path === "/runs/costs")
    return json({ runs: (url.searchParams.get("ids") ?? "").split(",").map((id) => ({ run_id: id, cost: { usd: COST.get(id) ?? 2.1, uncosted_harnesses: [] } })) });
  if (path === "/runs" && url.searchParams.get("archived") === "only") {
    const q = (url.searchParams.get("q") ?? "").toLowerCase();
    const all = useFake.getState().archived.filter((r) => (r.name ?? "").toLowerCase().includes(q));
    const o = Number(url.searchParams.get("offset")), l = Number(url.searchParams.get("limit"));
    return json(all.slice(o, o + l), 200, { "x-total-count": String(all.length) });
  }
  const m = path.match(/^\/runs\/([^/]+)\/commands$/);
  if (m) return command(decodeURIComponent(m[1]), body);
  return json([]);
};
