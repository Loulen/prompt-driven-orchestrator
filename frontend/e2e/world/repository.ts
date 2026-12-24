import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

/** The identity of every commit of the suite, the daemon's included. */
export const gitconfig = `[user]
	name = Ada
	email = ada@example.com
[init]
	defaultBranch = main
[commit]
	gpgsign = false
[protocol "file"]
	allow = always
`;

/** A git repository a Run works on. */
export class Repository {
  constructor(
    readonly dir: string,
    private readonly env: Record<string, string>,
  ) {}

  get name(): string {
    return path.basename(this.dir);
  }

  create(files: Record<string, string>): this {
    fs.mkdirSync(this.dir, { recursive: true });
    this.git("init", "-q");
    this.commit("first commit", files);
    return this;
  }

  git(...args: string[]): string {
    return execFileSync("git", args, { cwd: this.dir, env: this.env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  }

  commit(message: string, files: Record<string, string>): void {
    for (const [name, text] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(this.dir, name)), { recursive: true });
      fs.writeFileSync(path.join(this.dir, name), text);
    }
    this.git("add", "-A");
    this.git("commit", "-q", "--allow-empty", "-m", message);
  }

  /** A bare `origin` beside it, holding the current branch. */
  withOrigin(): this {
    const bare = `${this.dir}.origin.git`;
    execFileSync("git", ["clone", "-q", "--bare", this.dir, bare], { env: this.env, stdio: "ignore" });
    this.git("remote", "add", "origin", bare);
    this.git("fetch", "-q", "origin");
    this.git("remote", "set-head", "origin", "main");
    this.git("branch", "-q", "--set-upstream-to=origin/main", "main");
    return this;
  }
}
