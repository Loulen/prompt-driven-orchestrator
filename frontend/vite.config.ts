import { defineConfig } from 'vitest/config'
import react, { reactCompilerPreset } from '@vitejs/plugin-react'
import babel from '@rolldown/plugin-babel'
import tailwindcss from '@tailwindcss/vite'
import path from 'path'
import type { Plugin } from 'vite'

/**
 * The unit tests render the views `lazyView` splits off without waiting for a
 * file: `const X = lazyView(() => import("./X"), …)` gets the component itself
 * as its last argument. The built interface, which the end-to-end tests play,
 * loads them on demand.
 */
const inlineLazyViews: Plugin = {
  name: 'pdo:inline-lazy-views',
  enforce: 'pre',
  transform(code, id) {
    if (!process.env.VITEST || !code.includes('lazyView(() => import(')) return
    const imports: string[] = []
    const out = code.replace(
      /lazyView\(\(\) => import\((["'][^"']+["'])\)(?:, (\{[^\n]*\}))?\)/g,
      (_, from, options) => {
        const name = `__inlined${imports.length}`
        imports.push(`import ${name} from ${from};`)
        return `lazyView(() => import(${from}), ${options ?? '{}'}, () => ${name})`
      },
    )
    if (!id.includes('node_modules')) return { code: `${imports.join(' ')} ${out}`, map: null }
  },
}

const daemonPort = process.env.PDO_PORT ?? '5172'
const daemonTarget = `http://127.0.0.1:${daemonPort}`
/** A prefix that also carries a WebSocket: see the comment above `/ws`. */
const daemonSocket = { target: daemonTarget, ws: true, rewriteWsOrigin: true, changeOrigin: true }

export default defineConfig({
  // The React compiler memoises every component and hook: a change of the shell
  // re-renders what reads it, not the whole tree. The lint already holds the
  // source to its rules (`eslint-plugin-react-hooks`).
  plugins: [inlineLazyViews, react(), babel({ presets: [reactCompilerPreset()] }), tailwindcss()],
  build: {
    // crates/pdo/build.rs sets PDO_FRONTEND_OUT_DIR to a folder under cargo's
    // OUT_DIR, the one the daemon embeds (#21): a cargo build never writes
    // `dist/` into the source tree. Vite only empties an outDir outside the
    // project root when told to.
    outDir: process.env.PDO_FRONTEND_OUT_DIR ?? 'dist',
    emptyOutDir: true,
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            // What the page needs at once, in one file.
            { name: 'index', tags: ['$initial'], priority: 2 },
            // The front's modules several views share, gathered by the views
            // that use them: a hundred files of 1 KB cost more than they save.
            {
              name: 'shared',
              test: /[\\/]src[\\/]|[\\/]lucide-react[\\/]/,
              minShareCount: 2,
              entriesAware: true,
              entriesAwareMergeThreshold: 40_000,
              priority: 1,
            },
          ],
        },
      },
    },
  },
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  server: {
    host: true,
    // Every top-level path prefix the daemon serves needs its entry here: the
    // router is assembled in `crates/pdo/src/contexts/mod.rs`, one `router()`
    // per bounded context (ADR-0079). A prefix missing here answers 200 with the
    // SPA shell in `make dev`, and any smoke test lies.
    proxy: {
      // #564: the daemon checks the WebSocket `Origin` on BOTH WS routes as a
      // DNS-rebinding / CSWSH guard. In `make dev` the browser's Origin is the
      // Vite dev server (`:5173`), not the daemon, so without rewriting it the
      // daemon answers 403 and the dashboard/terminal go dark. `rewriteWsOrigin`
      // sets the upstream Origin to the proxy target so the check passes — the
      // dev-only counterpart to `PDO_ALLOWED_WS_ORIGINS` in prod, and it never
      // touches the shipped binary's defaults. (This also fixes the PTY terminal,
      // which was silently broken under Vite dev for the same reason.)
      // `changeOrigin` rewrites the `Host` with it: the daemon's same-site guard
      // refuses an upgrade whose Origin is not the Host it was sent to.
      '/ws': daemonSocket,
      '/sessions': daemonSocket,
      '/runs': daemonTarget,
      // ADR-0088: `/pipelines/{id}/draft` is the shared draft's WebSocket.
      '/pipelines': daemonSocket,
      '/library': daemonTarget,
      // #345: POST /nodes/parse — a top-level route, so it needs its own proxy
      // entry (else dev GET/POST lie: SPA 200 / POST 404).
      '/nodes': daemonTarget,
      '/repos': daemonTarget,
      '/triggers': daemonTarget,
      '/stale': daemonTarget,
      // CORE-396: the Santé du disque. New top-level `/disk` prefix, so it needs
      // its own entry (else dev GET /disk/health lies with a SPA 200).
      '/disk': daemonTarget,
      // CORE-521: the setup of the starter pipelines. New top-level
      // `/starter-pipelines` prefix, so it needs its own entry.
      '/starter-pipelines': daemonTarget,
      '/settings': daemonTarget,
      // ADR-0090: the telemetry export's status and test export.
      '/telemetry': daemonTarget,
      // ADR-0090: the Prometheus scrape.
      '/metrics': daemonTarget,
      // #377: instance stats cockpit. New top-level `/stats` prefix, so it needs
      // its own proxy entry (else dev GET /stats/* lies with a SPA 200).
      '/stats': daemonTarget,
      // #431: generic filesystem explorer, renamed from `/repos/browse`. New
      // top-level `/fs` prefix, so it needs its own entry — same trap as `/nodes`
      // (#345) and `/stats` (#377): without it a dev GET /fs/browse answers 200
      // with the SPA and any smoke test would lie.
      '/fs': daemonTarget,
      // #507: out-of-Run audit feed. New top-level `/audit` prefix — same trap
      // as `/nodes`/`/stats`/`/fs`: without it a dev GET /audit answers 200 with
      // the SPA.
      '/audit': daemonTarget,
      '/pages': daemonTarget,
      // #552: Projets (harness middle tier + group-header pencil). New top-level
      // `/projects` prefix — same trap as `/audit`: without it a dev
      // GET/POST /projects answers 200 with the SPA and the pencil would silently
      // no-op.
      '/projects': daemonTarget,
      // #697: version check (`GET /update`, `POST /update/check`). New top-level
      // prefix — same trap as the others: without it a dev GET /update answers 200
      // with the SPA and the section would render nothing, silently.
      '/update': daemonTarget,
      // ADR-0081 (#931): the extensions. `GET /ext` lists them and their UI
      // slots, `/ext/<id>/…` are each extension's own routes (its UI bundle
      // included). Same trap as the others: without it a dev GET /ext answers
      // 200 with the SPA and no extension ever shows up.
      '/ext': daemonTarget,
      // The installed extensions (`GET/POST /installed-extensions`, `DELETE`
      // and `POST …/restart` on one). Same trap: without it a dev GET answers
      // the SPA and the Installed list stays empty.
      '/installed-extensions': daemonTarget,
      // The Marketplace: the Sources d'extensions (`/extension-sources`, its
      // token and refresh on one) and what they publish (`/marketplace`, its
      // `readme` and `install`). Same trap: without them the Marketplace and
      // Settings › Sources read the SPA shell and stay empty.
      '/extension-sources': daemonTarget,
      '/marketplace': daemonTarget,
      // 0.8: who the UI is (`GET /actors/me`) and the Actors' display names
      // (`POST /actors/display`). Same trap: without it the sign-in gate reads
      // the SPA shell and never redirects.
      '/actors': daemonTarget,
      // The Destinations de bug report (`GET /bug-report/destinations`, `POST
      // /bug-report`, `PUT /bug-report/last`). Same trap: without it a dev GET
      // answers the SPA and « Send to » lists the core's issues alone.
      '/bug-report': daemonTarget,
      // CORE-3: `GET /resources`, the catalogue of the Ressources an extension
      // of rights reads. Same trap: without it a dev GET answers the SPA.
      '/resources': daemonTarget,
      // CORE-5: `POST /authorize`, the question of authorization (hides the
      // loupe and the Projets a Run cannot be created in).
      '/authorize': daemonTarget,
      // The Marque's logos (`mark.svg`, `lockup.svg`, `favicon.svg`): the daemon
      // serves its binary's, ahead of the files of `public/shared/`.
      '/shared/brand': daemonTarget,
    },
  },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['./src/test/setup.ts'],
    // The Playwright specs are not vitest's; the e2e harness's pure logic
    // (`e2e/*.test.ts`, e.g. the run ledger) is.
    exclude: ['e2e/**/*.spec.ts', 'node_modules/**'],
    // Heavy App/EditCanvas jsdom renders routinely exceed vitest's 5s default
    // when the suite runs on a loaded machine (parallel workers); the failures
    // were pure timeouts moving between unrelated heavy tests run to run.
    // 20s matches the per-test bump already used for the mermaid import test.
    testTimeout: 20_000,
  },
})
