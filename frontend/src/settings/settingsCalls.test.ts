import { afterEach, describe, expect, it, vi } from "vitest";
import { workspaceDaemon } from "../test/workspaceDaemon";
import * as agentDefault from "./api/agentDefault";
import * as agentProfiles from "./api/agentProfiles";
import * as appearance from "./api/appearance";
import * as extensions from "./api/installedExtensions";
import * as settings from "./api/settings";
import * as telemetry from "./api/telemetry";

const PROFILE = { name: "Deep" } as never;

/** Each call of Settings: what it does, the name a failure gives it, then what it sends. */
const CALLS: [() => Promise<unknown>, string, string][] = [
  [() => settings.fetchSettings(), "GET /settings", "GET /settings"],
  [() => settings.updateSettings({ autocomplete: false } as never), "Saving settings", "PUT /settings {\"autocomplete\":false}"],
  [() => agentDefault.fetchAgentDefault(), "GET /actors/me/agent-default", "GET /actors/me/agent-default"],
  [() => agentDefault.saveAgentDefault(null), "Saving your default agent profile", "PUT /actors/me/agent-default {\"profile_id\":null}"],
  [() => appearance.fetchAppearance(), "GET /actors/me/appearance", "GET /actors/me/appearance"],
  [() => appearance.saveAppearance({ theme: "dark" } as never), "Saving appearance", "PUT /actors/me/appearance {\"theme\":\"dark\"}"],
  [() => agentProfiles.fetchAgentProfiles(), "GET /settings/agent-profiles", "GET /settings/agent-profiles"],
  [() => agentProfiles.createAgentProfile(PROFILE), "Creating agent profile", "POST /settings/agent-profiles {\"name\":\"Deep\"}"],
  [() => agentProfiles.updateAgentProfile("a?1", PROFILE), "Saving agent profile", "PUT /settings/agent-profiles/a?1 {\"name\":\"Deep\"}"],
  [() => agentProfiles.deleteAgentProfile("a?1"), "Deleting agent profile", "DELETE /settings/agent-profiles/a?1"],
  [() => agentProfiles.fetchAgentProfileReferents("a?1"), "GET /settings/agent-profiles/a%3F1/referents", "GET /settings/agent-profiles/a?1/referents"],
  [() => extensions.fetchInstalledExtensions(), "GET /installed-extensions", "GET /installed-extensions"],
  [() => extensions.fetchExtensionContract(), "GET /installed-extensions/contract", "GET /installed-extensions/contract"],
  [() => extensions.installExtensionFromFile("/x.zip"), "Installing extension", "POST /installed-extensions {\"path\":\"/x.zip\"}"],
  [() => extensions.restartExtension("x?1"), "Restarting extension", "POST /installed-extensions/x?1/restart"],
  [() => extensions.removeExtension("x?1"), "Removing extension", "DELETE /installed-extensions/x?1"],
  [() => extensions.removeExtension("x?1", true), "Removing extension", "DELETE /installed-extensions/x?1 {\"confirmed\":\"true\"}"],
  [() => extensions.purgeExtensionData("x?1"), "Purging extension data", "DELETE /installed-extensions/x?1/data"],
  [() => telemetry.fetchTelemetryStatus(), "GET /telemetry/status", "GET /telemetry/status"],
  [() => telemetry.sendTestExport(), "Testing telemetry export", "POST /telemetry/test-export"],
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
