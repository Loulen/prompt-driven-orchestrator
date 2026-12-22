import { afterEach, describe, expect, it, vi } from "vitest";
import { workspaceDaemon } from "../test/workspaceDaemon";
import * as browse from "./api/browse";
import * as env from "./api/envVars";
import * as projects from "./api/projects";
import * as provisioning from "./api/provisioning";
import * as repos from "./api/repos";

const RULES = { copy: [], hardlink: [], symlink: [] };

/** Each call of the workspace: what it does, by the name a failure gives it, then what it sends. */
const CALLS: [() => Promise<unknown>, string, string][] = [
  [() => projects.fetchProjects(), "GET /projects", "GET /projects"],
  [() => projects.fetchDeletedProjects(), "GET /projects/deleted", "GET /projects/deleted"],
  [() => projects.createProject("Shop"), "Creating project", "POST /projects {\"name\":\"Shop\"}"],
  [() => projects.createProject("Shop", ["/r"]), "Creating project", "POST /projects {\"name\":\"Shop\",\"members\":[\"/r\"]}"],
  [() => projects.updateProject("p/1", { name: "Shop" }), "Saving project", "PATCH /projects/p/1 {\"name\":\"Shop\"}"],
  [() => projects.addProjectMember("p/1", "/r"), "Adding project member", "POST /projects/p/1/members {\"path\":\"/r\"}"],
  [() => projects.setProjectMemberRole("p/1", "/r", "primary"), "Setting the role of a repository", "PATCH /projects/p/1/members {\"path\":\"/r\",\"role\":\"primary\"}"],
  [() => projects.setProjectMemberBranch("p/1", "/r", null), "Setting the source branch of a repository", "PATCH /projects/p/1/members {\"path\":\"/r\",\"source_branch\":null}"],
  [() => projects.removeProjectMember("p/1", "/r"), "Removing project member", "DELETE /projects/p/1/members {\"path\":\"/r\"}"],
  [() => projects.deleteProject("p/1"), "Deleting project", "DELETE /projects/p/1"],
  [() => env.fetchInstanceEnv(), "GET /settings/env", "GET /settings/env"],
  [() => env.saveInstanceEnv([]), "Saving environment variables", "PUT /settings/env []"],
  [() => env.fetchProjectEnv("p/1"), "GET /projects/p%2F1/env", "GET /projects/p/1/env"],
  [() => env.saveProjectEnv("p/1", []), "Saving project environment variables", "PUT /projects/p/1/env []"],
  [() => provisioning.fetchInstanceProvisioning(), "GET /settings/provisioning", "GET /settings/provisioning"],
  [() => provisioning.saveInstanceProvisioning(RULES), "Saving provisioning rules", "PUT /settings/provisioning {\"copy\":[],\"hardlink\":[],\"symlink\":[]}"],
  [() => provisioning.fetchProjectProvisioning("p/1"), "GET /projects/p%2F1/provisioning", "GET /projects/p/1/provisioning"],
  [() => provisioning.saveProjectProvisioning("p/1", RULES), "Saving project provisioning", "PUT /projects/p/1/provisioning {\"copy\":[],\"hardlink\":[],\"symlink\":[]}"],
  [() => provisioning.previewProvisioning("/r", "run", RULES), "POST /repos/provisioning/preview", "POST /repos/provisioning/preview {\"repository\":\"/r\",\"git_ref\":\"HEAD\",\"scope\":\"run\",\"rules\":{\"copy\":[],\"hardlink\":[],\"symlink\":[]},\"project_id\":null}"],
  [() => browse.browseFs(), "GET /fs/browse", "GET /fs/browse"],
  [() => browse.browseFs("/r é", { files: true, hidden: true }), "GET /fs/browse", "GET /fs/browse {\"path\":\"/r é\",\"files\":\"true\",\"hidden\":\"true\"}"],
  [() => repos.validateRepo("/r é"), "GET /repos/validate?path=%2Fr%20%C3%A9", "GET /repos/validate {\"path\":\"/r é\"}"],
  [() => repos.createRepo(null, "new"), "Creating repository", "POST /repos/create {\"name\":\"new\",\"files\":[]}"],
  [() => repos.createRepo("/r", "new", [{ path: "a", content: "b" }], "p1"), "Creating repository", "POST /repos/create {\"parent\":\"/r\",\"name\":\"new\",\"files\":[{\"path\":\"a\",\"content\":\"b\"}],\"project_id\":\"p1\"}"],
  [() => repos.fetchRepoRemote("/r é"), "GET /repos/remote", "GET /repos/remote {\"path\":\"/r é\"}"],
  [() => repos.listBranches("/r é"), "GET /repos/branches", "GET /repos/branches {\"path\":\"/r é\"}"],
  [() => repos.listBranches("/r", "main"), "GET /repos/branches", "GET /repos/branches {\"path\":\"/r\",\"fixed\":\"main\"}"],
  [() => repos.fetchRemotes("/r é", "main"), "Fetching remotes", "POST /repos/fetch {\"path\":\"/r é\",\"fixed\":\"main\"}"],
  [() => repos.fastForwardBranch("/r", "main", "next").then((o) => { if (o.kind === "error") throw new Error(o.message); }), "Fast-forwarding branch", "POST /repos/fast-forward {\"path\":\"/r\",\"fixed\":\"next\"} {\"branch\":\"main\"}"],
  [() => repos.fetchRecentRepos(), "GET /repos/recent", "GET /repos/recent"],
  [() => repos.fetchCloneTarget("u"), "GET /repos/clone-target", "GET /repos/clone-target {\"url\":\"u\"}"],
  [() => repos.fetchCloneTarget("u", "p1"), "GET /repos/clone-target", "GET /repos/clone-target {\"url\":\"u\",\"project_id\":\"p1\"}"],
  [() => repos.startClone({ url: "u" }), "Cloning repository", "POST /repos/clones {\"url\":\"u\"}"],
  [() => repos.fetchClones(), "GET /repos/clones", "GET /repos/clones"],
  [() => repos.fetchClone("c/1"), "GET /repos/clones", "GET /repos/clones/c/1"],
  [() => repos.cancelClone("c/1"), "Cancelling clone", "DELETE /repos/clones/c/1"],
];

describe("the calls to the daemon", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("send what the daemon expects, and name what failed when it does not answer", async () => {
    const got: string[][] = [];
    for (const [call] of CALLS) {
      const daemon = workspaceDaemon({});
      await call().catch(() => null);
      const [line] = daemon.sent(/./);
      vi.stubGlobal("fetch", () => Promise.reject(new Error("offline")));
      const failure = await call().then(() => "no failure", (e: Error) => e.message);
      got.push([failure, line]);
    }
    expect(got).toEqual(CALLS.map(([, failure, line]) => [`${failure} failed: could not reach localhost:3000 (offline).`, line]));
  });
});
