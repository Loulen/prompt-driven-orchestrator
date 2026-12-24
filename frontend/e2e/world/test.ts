import { expect, test as base } from "@playwright/test";
import fs from "node:fs";
import path from "node:path";

import { e2ePort } from "../e2e-home";
import { Daemon } from "./daemon";
import { writePipeline, type PipelineSpec } from "./pipeline";
import { Repository } from "./repository";

export { expect };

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
    if (info.status !== info.expectedStatus) await info.attach("daemon.log", { body: world.output });
    await world.destroy();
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
