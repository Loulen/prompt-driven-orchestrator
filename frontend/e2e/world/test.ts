import { expect, test as base } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";

import { e2ePort } from "../e2e-home";
import { Daemon } from "./daemon";
import { writePipeline, type PipelineSpec } from "./pipeline";
import { Repository } from "./repository";

export { expect };

interface RunEvent {
  ts: string;
  kind: string;
  node_id?: string | null;
  iter?: number | null;
  payload?: { reason?: unknown } | null;
}

/** The PDO of a journey: a real daemon of its own, repositories, a library, a fake `claude`. */
export class World extends Daemon {
  /** The errors the browser is expected to log in this test: each one must come. */
  readonly expectedErrors: RegExp[] = [];

  repository(name: string, files: Record<string, string> = { "README.md": `# ${name}\n` }): Repository {
    return new Repository(path.join(this.home, name), this.env).create(files);
  }

  pipeline(id: string, spec: PipelineSpec): void {
    writePipeline(this.home, id, spec);
  }

  /**
   * The hour of every Trigger comes while the machine is off: the daemon finds it behind it when it
   * starts, as after a night. A real Trigger fires at best once a minute.
   */
  async theHourComes(): Promise<void> {
    await this.stop();
    const { DatabaseSync } = await import("node:sqlite");
    const database = new DatabaseSync(path.join(this.home, ".pdo", "app", ".pdo", "pdo.db"));
    database.exec("UPDATE triggers SET next_fire_at = '2020-01-01T09:00:00+00:00' WHERE next_fire_at IS NOT NULL");
    database.close();
    await this.start();
  }

  /**
   * What PDO wrote of each Run, one line per event, and the nodes it could not start or lost: a
   * journey that waits for such a node only sees that nothing comes.
   */
  async account(): Promise<{ events: string; interrupted: string[] }> {
    const read = <T>(route: string): Promise<T[]> => fetch(this.url + route).then((answer) => (answer.ok ? answer.json() : []), () => []);
    const interrupted: string[] = [];
    let events = "";
    for (const run of await read<{ run_id: string; name?: string }>("/runs")) {
      const name = run.name ?? run.run_id;
      events += `==== ${name}\n`;
      for (const event of await read<RunEvent>(`/runs/${run.run_id}/events`)) {
        events += `${[event.ts, event.kind, event.node_id, event.iter, JSON.stringify(event.payload)].join(" ")}\n`;
        if (event.kind === "node_interrupted") interrupted.push(`${name}: PDO interrupted ${event.node_id}: ${String(event.payload?.reason).trim()}`);
      }
    }
    return { events, interrupted };
  }

  read(...parts: string[]): string {
    return fs.readFileSync(path.join(this.home, ...parts), "utf8");
  }
}

const AWAY = /net::ERR_(CONNECTION_(REFUSED|RESET|CLOSED)|EMPTY_RESPONSE|INCOMPLETE_CHUNKED_ENCODING)|WebSocket connection to/;

export const test = base.extend<{ world: World }>({
  // eslint-disable-next-line no-empty-pattern -- Playwright reads the names of this pattern
  world: async ({}, provide, info) => {
    // Above the port of the daemon the other browser tests share.
    const world = new World(e2ePort() + 10 + info.parallelIndex);
    await world.create();
    await provide(world);
    const failed = info.status !== info.expectedStatus;
    const { events, interrupted } = failed ? await world.account() : { events: "", interrupted: [] };
    if (failed) {
      await info.attach("events.log", { body: events });
      await info.attach("daemon.log", { body: world.output });
    }
    await world.destroy();
    // Said beside the journey's own failure, which it may explain.
    if (interrupted.length > 0) throw new Error(interrupted.join("\n"));
  },
  baseURL: async ({ world }, provide) => provide(world.url),
  viewport: { width: 1440, height: 900 },
  // The welcome window, which a fresh PDO opens on, belongs to the journey of a first start.
  storageState: async ({ baseURL }, provide) =>
    provide({ cookies: [], origins: [{ origin: baseURL!, localStorage: [{ name: "pdo.tour.offered", value: "1" }] }] }),
  // Whatever a journey does, the page throws nothing and logs no error. While the daemon is
  // away, the browser itself logs each call that finds nobody.
  page: async ({ page, world }, provide) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && !(world.wasDown && AWAY.test(message.text())) && errors.push(message.text()));
    await provide(page);
    const { expectedErrors } = world;
    expect(errors.filter((error) => !expectedErrors.some((expected) => expected.test(error)))).toEqual([]);
    expect(expectedErrors.filter((expected) => !errors.some((error) => expected.test(error)))).toEqual([]);
  },
});

/** The prompt of an agent, and what the fake `claude` does of it (agent/claude.mjs). */
export const act = (task: string, script: string): string => `${task}\n\n\`\`\`\`act\n${script.trim()}\n\`\`\`\`\n`;
