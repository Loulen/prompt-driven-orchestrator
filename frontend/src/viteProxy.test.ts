/**
 * The dev server's WebSocket proxy (`make dev`). The daemon refuses an upgrade
 * whose `Origin` is neither its own nor the `Host` it was sent to (its same-site
 * guard): behind Vite, both must name the daemon, or the page stays
 * « Daemon: disconnected ». Played through a real Vite server, in front of a
 * daemon that only keeps the headers it receives.
 */
import { createServer as createHttpServer, request, type IncomingHttpHeaders } from "node:http";
import type { AddressInfo } from "node:net";
import { createServer as createViteServer } from "vite";
import { afterEach, describe, expect, it, vi } from "vitest";

const cleanups: (() => Promise<unknown>)[] = [];

afterEach(async () => {
  for (const cleanup of cleanups.splice(0).reverse()) await cleanup();
  vi.unstubAllEnvs();
});

/** A daemon that notes the headers of each upgrade, then refuses it. */
async function daemon() {
  const upgrades: IncomingHttpHeaders[] = [];
  const server = createHttpServer();
  server.on("upgrade", (req, socket) => {
    upgrades.push(req.headers);
    socket.end("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
  });
  await new Promise<void>((ready) => server.listen(0, "127.0.0.1", ready));
  cleanups.push(() => new Promise((closed) => server.close(closed)));
  return { upgrades, port: (server.address() as AddressInfo).port };
}

/** Vite's dev server with the repository's proxy; returns its port. */
async function devServer(daemonPort: number) {
  vi.stubEnv("PDO_PORT", String(daemonPort));
  vi.resetModules();
  const { default: config } = await import("../vite.config");
  const vite = await createViteServer({
    configFile: false,
    logLevel: "silent",
    optimizeDeps: { noDiscovery: true },
    server: { host: "127.0.0.1", port: 0, watch: null, proxy: config.server?.proxy },
  });
  await vite.listen();
  cleanups.push(() => vite.close());
  return (vite.httpServer!.address() as AddressInfo).port;
}

/** What a page of the dev server sends to open a WebSocket; resolves on the answer. */
function openSocket(port: number, path: string) {
  return new Promise<void>((answered, failed) => {
    const req = request({
      host: "127.0.0.1",
      port,
      path,
      headers: {
        Host: `localhost:${port}`,
        Origin: `http://localhost:${port}`,
        Connection: "Upgrade",
        Upgrade: "websocket",
        "Sec-WebSocket-Version": "13",
        "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
      },
    });
    req.on("response", (res) => {
      res.resume();
      answered();
    });
    req.on("error", failed);
    req.end();
  });
}

describe("the dev server's WebSocket proxy", () => {
  it("sends every upgrade as the daemon's own: Host and Origin both name it", async () => {
    const { upgrades, port } = await daemon();
    const dev = await devServer(port);
    for (const path of ["/ws", "/sessions/s1/terminal", "/pipelines/p1/draft"]) {
      await openSocket(dev, path);
      const { host, origin } = upgrades.at(-1)!;
      expect({ path, host, origin }).toEqual({
        path,
        host: `127.0.0.1:${port}`,
        origin: `http://127.0.0.1:${port}`,
      });
    }
    expect(upgrades).toHaveLength(3);
  });
});
