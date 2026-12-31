import { describe, expect, it } from "vitest";

import { e2eDaemonEnv, e2eHome, e2ePort, e2eRoot, realGitconfigs } from "./e2e-home";

describe("e2eHome", () => {
  it("is deterministic per port, under the temporary folder", () => {
    expect(e2eRoot(5273, "/tmp")).toBe("/tmp/pdo-e2e-5273");
    expect(e2eHome(5273, "/tmp")).toBe("/tmp/pdo-e2e-5273/home");
    expect(e2eHome(5273, "/tmp")).toBe(e2eHome(5273, "/tmp"));
    expect(e2eHome(5391, "/tmp")).not.toBe(e2eHome(5273, "/tmp"));
  });

  it("reads the port playwright.config reads", () => {
    expect(e2ePort({})).toBe(5273);
    expect(e2ePort({ PDO_E2E_PORT: "5391" })).toBe(5391);
  });
});

describe("e2eDaemonEnv", () => {
  const real = {
    HOME: "/home/dev",
    PATH: "/usr/bin",
    PDO_SESSION_CAP: "64",
    PDO_NODE_ID: "impl",
    PDO_DAEMON_NO_CLEANUP: "1",
    CLAUDE_CONFIG_DIR: "/home/dev/.claude-work",
    XDG_CONFIG_HOME: "/home/dev/.config",
    XDG_DATA_HOME: "/home/dev/.local/share",
    XDG_STATE_HOME: "/home/dev/.local/state",
    XDG_CACHE_HOME: "/home/dev/.cache",
  };

  it("replaces HOME and keeps the rest of the caller's environment", () => {
    const env = e2eDaemonEnv(real, "/tmp/pdo-e2e-5273/home");
    expect(env.HOME).toBe("/tmp/pdo-e2e-5273/home");
    expect(env.PATH).toBe("/usr/bin");
  });

  it("keeps the real toolchains, from the real home when not set", () => {
    const env = e2eDaemonEnv(real, "/tmp/h");
    expect(env.CARGO_HOME).toBe("/home/dev/.cargo");
    expect(env.RUSTUP_HOME).toBe("/home/dev/.rustup");
    expect(env.COREPACK_HOME).toBe("/home/dev/.cache/node/corepack");
    expect(env.PDO_HARNESS_PROBE_PATH).toBe("/usr/bin");
  });

  it("keeps toolchains the caller set", () => {
    const env = e2eDaemonEnv({ ...real, CARGO_HOME: "/opt/cargo", RUSTUP_HOME: "/opt/rustup", COREPACK_HOME: "/opt/cp" }, "/tmp/h");
    expect(env.CARGO_HOME).toBe("/opt/cargo");
    expect(env.RUSTUP_HOME).toBe("/opt/rustup");
    expect(env.COREPACK_HOME).toBe("/opt/cp");
  });

  it("drops what leads back to the real home, and the node marks", () => {
    const env = e2eDaemonEnv(real, "/tmp/h");
    for (const key of [
      "CLAUDE_CONFIG_DIR",
      "XDG_CONFIG_HOME",
      "XDG_DATA_HOME",
      "XDG_STATE_HOME",
      "XDG_CACHE_HOME",
      "PDO_NODE_ID",
      "PDO_DAEMON_NO_CLEANUP",
    ]) {
      expect(env).not.toHaveProperty(key);
    }
  });

  it("drops every inherited PDO_* but the build and harness knobs", () => {
    const node = {
      ...real,
      PDO_TOKEN: "fake-596",
      PDO_DAEMON_URL: "http://127.0.0.1:9",
      PDO_RUN_ID: "fake-run",
      PDO_ATTEMPT: "2",
      PDO_NODE_ITER: "1",
      PDO_PUBLIC_URL: "https://example.test",
      PDO_E2E_PORT: "5391",
      PDO_SKIP_FRONTEND_BUILD: "1",
      PDO_FRONTEND_DIST: "/opt/dist",
      PDO_HARNESS_PROBE_PATH: "/opt/bin",
    };
    const env = e2eDaemonEnv(node, "/tmp/h");
    for (const key of [
      "PDO_TOKEN",
      "PDO_DAEMON_URL",
      "PDO_RUN_ID",
      "PDO_ATTEMPT",
      "PDO_NODE_ITER",
      "PDO_PUBLIC_URL",
      "PDO_SESSION_CAP",
    ]) {
      expect(env).not.toHaveProperty(key);
    }
    expect(env.PDO_E2E_PORT).toBe("5391");
    expect(env.PDO_SKIP_FRONTEND_BUILD).toBe("1");
    expect(env.PDO_FRONTEND_DIST).toBe("/opt/dist");
    expect(env.PDO_HARNESS_PROBE_PATH).toBe("/opt/bin");
  });

  it("drops every inherited GIT_*, for a fixed git identity", () => {
    const node = {
      ...real,
      GIT_CONFIG_GLOBAL: "/run/gitconfig",
      GIT_CONFIG_COUNT: "1",
      GIT_CONFIG_KEY_0: "credential.helper",
      GIT_CONFIG_VALUE_0: "fake-735",
      GIT_ASKPASS: "",
      GIT_AUTHOR_NAME: "Node",
      GITHUB_TOKEN: "fake-735",
    };
    const env = e2eDaemonEnv(node, "/tmp/h");
    expect(Object.fromEntries(Object.entries(env).filter(([key]) => key.startsWith("GIT_")))).toEqual({
      GIT_AUTHOR_NAME: "PDO E2E",
      GIT_AUTHOR_EMAIL: "e2e@pdo.invalid",
      GIT_COMMITTER_NAME: "PDO E2E",
      GIT_COMMITTER_EMAIL: "e2e@pdo.invalid",
    });
    expect(env.GITHUB_TOKEN).toBe("fake-735");
  });

  it("leaves its input untouched", () => {
    const caller = { ...real, GIT_AUTHOR_NAME: "Node", GIT_ASKPASS: "" };
    const input = { ...caller };
    e2eDaemonEnv(input, "/tmp/h");
    expect(input).toEqual(caller);
  });

  it("copies the real git configuration, both of its places", () => {
    expect(realGitconfigs({ HOME: "/home/dev" })).toEqual([
      "/home/dev/.gitconfig=.gitconfig",
      "/home/dev/.config/git/config=.config/git/config",
    ]);
    expect(realGitconfigs({ HOME: "/home/dev", XDG_CONFIG_HOME: "/cfg" })[1]).toBe("/cfg/git/config=.config/git/config");
  });
});
