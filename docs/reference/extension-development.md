# Writing an extension for PDO

How to write, try, publish and keep working an **installed extension**: one that a PDO instance
installs while it runs, from a **Source** (a GitHub repository), with no restart and no rebuild of
PDO. This is the whole path; the other pages of this folder are the reference it points to.

- An example to start from: [`extensions/example`](https://github.com/Loulen/pdo-extensions/tree/main/extensions/example)
  in [`Loulen/pdo-extensions`](https://github.com/Loulen/pdo-extensions), the repository of PDO's
  open source extensions (one hook, one route, one screen, built in its CI, never published). Take
  it out into your own repository ([below](#start-from-the-example)), rename it, replace what it
  does.
- [extension-api.md](extension-api.md): the hooks, the Host, the Manifest.
- [extension-ui.md](extension-ui.md): the screens an extension adds.
- [extension-release.md](extension-release.md): the index a Source publishes.

## The model

An installed extension is **an executable of its own**, one per extension. The daemon starts it,
watches it and starts it again when it crashes. They talk over a private local channel (the **Canal
d'extension**): HTTP and JSON over Unix sockets in a folder only the daemon's user can read, one
secret per extension, no TCP port.

- The code is the same `Extension` trait a compiled-in extension implements. Your `main` is one
  line, and a Distribution may still compile the same crate in.
- Hooks, the extension's own routes (`/ext/<id>/…`), and its calls to the **Host** all cross the
  channel.
- **There is no sandbox.** The extension runs with the rights of the daemon's user. What protects an
  instance is who installs (an Operation outside any Project, which an Administrator holds) and
  which Sources they pick. Say so in your README: people read the Pouvoirs déclarés (below) before
  confirming an install, and nothing enforces them.
- A crash does not take the daemon down. An extension that is down or silent past a hook's deadline
  gets the neutral answer of that hook: `authorize` refuses, the others take the trait's default.
- Linux and macOS only. Windows is not supported (the channel needs Unix sockets).

## Write one, from an empty folder

You need Rust (stable). A screen needs Node.js 22+ as well; this first extension has none.

```sh
cargo new --lib hello && cd hello
```

`Cargo.toml`: the kit is the only dependency. It is not on crates.io; it is read from the PDO
repository, by git tag once a PDO release carries it (`tag = "<release tag>"`). While none does,
name a commit with `rev`: the value to use is the commit your PDO was built from, or the head of
`main` (`git ls-remote https://github.com/Loulen/prompt-driven-orchestrator refs/heads/main`).

```toml
[package]
name = "hello"
version = "0.1.0"
edition = "2021"

[lib]
name = "hello"

[[bin]]
name = "hello"
path = "src/main.rs"

[dependencies]
pdo-extension-kit = { git = "https://github.com/Loulen/prompt-driven-orchestrator", rev = "<commit sha>" }
```

`src/lib.rs`: the extension. `#[extension]` on the `impl` block declares exactly the hooks you
override, so the daemon sends you no other.

```rust
use pdo_extension_kit::axum::{routing::get, Router};
use pdo_extension_kit::{extension, Extension, Manifest};

#[derive(Default)]
pub struct Hello;

#[extension]
impl Extension for Hello {
    fn manifest(&self) -> Manifest {
        Manifest::new("hello", "Hello", env!("CARGO_PKG_VERSION"))
    }

    fn routes(&self) -> Option<Router> {
        Some(Router::new().route("/hi", get(|| async { "hello" })))
    }
}
```

`src/main.rs`: the one line.

```rust
fn main() -> std::process::ExitCode {
    pdo_extension_kit::run(hello::Hello)
}
```

The library plus a one-line executable is the shape to keep: a Distribution can compile your crate
in with `main_with(extensions)`.

## Try it locally

```sh
cargo build --release
mkdir -p dist/hello && cp target/release/hello dist/hello/extension
pdo ext install --file dist/hello     # a folder holding an executable named `extension`, or the executable
pdo ext list                          # hello  installed  0.1.0  running
curl "$PDO_DAEMON_URL/ext/hello/hi"   # hello
```

The daemon copies the executable, starts it, judges what it declares (a valid and free id, a
compatible contract) and only then lets it in. A refusal prints its reason and nothing stays.
Settings › Extensions › Installed does the same (Install from a file…). `pdo ext restart hello`
and `pdo ext remove hello` stop it; remove keeps its data in `~/.pdo/extensions/hello/`.

The repository of the example does the build, the screen bundle and the `dist/<id>/` folder with
`make build`.

## Start from the example

[`Loulen/pdo-extensions`](https://github.com/Loulen/pdo-extensions) holds one folder per extension
under `extensions/`, each with its own version, and the tooling that builds, publishes and indexes
them. Its `extensions/example/` is never published (`"publish": false` in its `extension.json`):
copy it out.

1. Create your repository and copy, from `Loulen/pdo-extensions`: the workspace `Cargo.toml`,
   `Cargo.lock`, `Makefile`, `package.json`, `scripts/`, `.github/workflows/`, `LICENSE`, and
   `extensions/example/` as `extensions/<your id>/`. Do not copy the other extensions nor
   `pdo-index.json` (the workflow writes yours); the tooling finds the extensions under
   `extensions/`. Run `cargo update --workspace` once and commit `Cargo.lock`: the build runs
   with `--locked`.
2. Rename it: `id`, `name` and `bin` in `extension.json`; `name`, `[lib] name` and `[[bin]] name`
   in its `Cargo.toml`; the library name in `src/main.rs`; `ID` and `NAME` in `src/lib.rs`.
   `make test` fails while `extension.json` and the code disagree.
3. Remove `"publish": false` from `extension.json`: your extension is then published by its tags.
4. Keep the kit's `git` and `rev` (or `tag`) in the workspace `Cargo.toml`: they name the PDO the
   extension is built for.
5. In your repository's settings, turn on immutable Releases, then publish (below) and add
   `<owner>/<repository>` as a Source in PDO.

The example's README gives the same steps next to the code.

## The manifest and the Pouvoirs déclarés

What the extension says about itself, in two places that must agree:

- `manifest()` in the code: `id` (lowercase letters, digits and `-`, starting with a letter or a
  digit; it names `/ext/<id>/` and the data folder and may not be used twice, compiled or installed),
  `name`, `version`, and its Ressources.
- `extension.json` in the repository (see the example): `description`, `hooks`, `adds`, `readme`,
  `contract`. A Source publishes the extension's id, name, description, README address, and per
  version the contract, the hooks, what it adds and its files in its **index** (the layout is in
  [extension-release.md](extension-release.md)); the Marketplace reads the index before installing.

The **Pouvoirs déclarés**, what the Administrator reads before confirming an install, are written by
PDO, never by you: one label of the core per hook you declare (`authorize` reads « Decides who may
do what in every Projet ») and per kind of thing you add (a screen, a Settings page, commands, web
addresses, skills), the hooks that decide rights and identity (`identify`, `admit`, `authorize`)
singled out first. A hook PDO has no label for shows by its name; an extension that declares no hook
is said to receive all of them. Under the list, always: the extension runs with PDO's rights,
unconfined. There is no free-text capabilities field: declare your hooks precisely (`#[extension]`
does it for you) and list in `adds` exactly the kinds your code adds: the install (or the update) is
refused when the handshake declares other hooks or adds another kind than the index says. An old
declaration that still carries `capabilities` is not refused, the field is ignored.


## Declared hooks

An extension declares at the handshake which hooks of the `Extension` trait it implements; the
daemon sends it those and no other, so a quiet extension costs nothing on a hook it does not
override. With `#[extension]` the declaration is derived from the `impl` block and cannot drift
from the code. Without it nothing is declared, every hook is sent (correct, slower) and the kit
says so on its standard error at startup. `extension.json`'s `hooks` repeats the list for the
Marketplace.

Every hook crosses the channel except `runner_provider`, `runner_transport` and
`runner_private_dirs` (see the last section). A hook is a `POST /_pdo/hook/<name>` with a JSON body and a JSON answer.

## The contract version

**One number** tells whether an extension runs on a PDO: the **Version de contrat**, two parts,
shown as **Extension API 1.0**. It is not the semver of the Rust crates. It covers what an
extension touches: the channel (the hooks, the Host calls, the lifecycle and the JSON they carry),
the UI slots, and the shared module `@pdo/extension-ui`.

- An **additive** change (a field with a default, a hook, a Host method, a location, a primitive)
  raises the **minor**.
- A **removal, a rename or a change of meaning** raises the **major**.
- An extension built for `N.m` runs on a PDO speaking `M.n` when `N = M` and `m ≤ n`: same major,
  and a minor the PDO has reached. That is the whole rule, one function (`check_contract` in
  `pdo-extension-api`) that the handshake, `pdo ext install` and the Marketplace all call.
- A refusal says which side is too old: *"…newer than the 1.3 this PDO speaks: this PDO is too
  old, update PDO"*, or *"…this PDO no longer runs major 1: the extension is too old, ask its
  author for a build against extension API 2 or newer"*.
- See the number of an instance: `pdo ext contract` (`--json` for scripts), the header of Settings
  › Extensions › Installed, `GET /installed-extensions/contract`. Your extension states its own at
  the handshake: the kit fills it, you never write it. An executable built before the number
  existed has none and is refused as too old.

**A major lives two majors.** When major N+1 ships, the daemon keeps accepting extensions built for
N, whatever their minor, so authors have a release cycle to rebuild (`OLDEST_ACCEPTED_MAJOR` is
N). When N+2 ships, N is no longer accepted. Outside a transition only the current major runs.

**React and the shared module.** The bundle of a screen imports `react`, `react/jsx-runtime`,
`react-dom` and `@pdo/extension-ui` from PDO's import map; it never embeds them. The major of the
shared module is the contract's major, so a bundle built for another one is not loaded and a
banner says so: it is the same number seen from the UI. The React major the front runs (19 today)
is a pin of the front, checked beside it; moving it breaks every bundle, so it is counted as a
removal and raises the contract major. The Rust version the crate declares (`api_version` in the
manifest) applies only to compiled extensions, which are built against the crate; an installed one
is judged by the contract alone.

**What decides that a change is a break** is a test, not a judgement. The core's suite keeps a
**frozen extension** per living major, built once and never edited
(`crates/pdo/tests/frozen/contract-<N>/`, with the recipe that built it). It replays its hooks, its
Host calls and its screen against the real daemon. Remove or rename something it uses, and the
suite fails: the way out is a new major. A release is also refused when the wire or UI surface
gained something (a `feat` or a breaking commit on the extension API, the kit or the shared module)
and the number did not move, unless the commit says `Contract: unchanged (<why>)`. That check sees
commits, not meaning: a `fix` that changes a behaviour is caught only by the frozen extension.

## The protocol, without the kit

Enough to write an extension in any language. `crates/pdo/examples/frozen_extension.rs` is a
complete speaker of it in about two hundred lines of Rust that uses none of the kit's types.

**What the daemon gives your process.** It starts your executable with its working folder set to
the extension's folder and hands over:

- the **listening socket on file descriptor 3** (like systemd's socket activation); you never pick
  a path or a port;
- `PDO_EXTENSION_SECRET`: your secret;
- `PDO_EXTENSION_HOST_SOCKET`: the path of the daemon's Unix socket for your calls to the Host;
- a **standard input that is a pipe the daemon holds**: leave when it reaches its end. That is how
  you never outlive a daemon that died.

Serve HTTP/1.1 on descriptor 3. **Every request, in both directions, carries your secret** in
`x-pdo-extension-secret`; refuse one without it (compare in constant time).

**Daemon -> you.**

| Request | You answer |
| --- | --- |
| `GET /_pdo/handshake` | The handshake: `{"channel": 1, "contract": "1.0", "manifest": {"id", "name", "version", "api_version", "resources"}, "ui": …, "cli": …, "routes": true, "skills": [], "hooks": ["authorize", "on_event"]}`. `hooks` omitted: every hook is sent. Do nothing else before it is accepted. |
| `POST /_pdo/start` `{"data_dir": "…"}` | `200`. Asked once, after the handshake was accepted: your data folder is `data_dir`, created. A refused extension never gets here and never touches data. |
| `POST /_pdo/hook/<name>` | The hook's answer as JSON. Only for hooks you declared. A deadline cuts you off (1 s on the request path, 2 s on a session launch, 30 s for a bug report). |
| `POST /_pdo/call`, `POST /_pdo/cli` | An Appel entre Extensions you are the callee of, and a `pdo ext <id> …` command. |
| anything else | Your own routes, as `/ext/<id>/…` with the prefix removed. The caller's Actor arrives as JSON in `x-pdo-actor`, the original URI in `x-pdo-original-uri`. Answer `404` with `x-pdo-no-route: 1` when no route matches. |

**You -> daemon.** `POST /host/call` on the host socket, with your secret and a body
`{"method": "authorize", "args": {…}}`: one JSON call per method of the Host trait. The daemon names
you by the secret, never by anything the body says, so you cannot act under another's id. The
answer is the method's result as JSON; a `Result` is `{"Ok": …}` / `{"Err": …}`.

The types that cross the channel are in `pdo-extension-api` (`channel`, `channel::host`). Their JSON
is part of the contract: it only grows within a major.

## Building per platform

PDO runs on Linux and macOS, on x86-64 and arm64. A published version carries **one executable per platform**,
named by target triple: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-apple-darwin`, `aarch64-apple-darwin`. The `release` workflow of `Loulen/pdo-extensions`
builds the four on a tag `<id>-v<version>` (the two macOS targets on a macOS runner) and fails
rather than publish a version missing one. Build the screen bundle once: it is the same on every platform, and the executable
serves it.

## Publishing in a Source

A Source is a GitHub repository (public, or private: whoever adds a private one gives PDO a token
that can read it) or the https address of an index hosted anywhere. It publishes an **index**,
`pdo-index.json` at the root of the repository's default branch for a repository: per extension
its id, name, description and README address, and per version the Version de contrat (`MAJOR.MINOR`),
the hooks, what it adds, and the full address, SHA-256 and size of its four executables and its
bundle. To publish: raise `version` in the crate, build and upload the files, add the version to the
index, commit. A version appears once per extension.

In `Loulen/pdo-extensions` (and in a repository taken out of its example), publishing is one tag:
raise `version` in `extensions/<id>/Cargo.toml`, commit, push the tag `<id>-v<version>`. The
`release` workflow then checks the tag (a tag whose version is not the crate's fails before
anything is built), builds that extension only for the four platforms, publishes an immutable
Release (a draft, every file attached, then published), and regenerates `pdo-index.json` from the
published Releases and commits it, one publication at a time. The full layout, and what makes an index an
error of its Source: [extension-release.md](extension-release.md).

## What an installed extension cannot do

- **Provide Runners.** `runner_provider`, `runner_transport` and `runner_private_dirs` stay for
  compiled extensions: the
  transport of a provider also runs in the `pdo runner` process on another machine, where no
  daemon installs or watches an extension. An installed extension keeps its hooks on the Runs
  whichever Runner executes them.
- **Run in a sandbox.** See the model.
- **Run on Windows.**
- **Talk to another extension directly.** It asks the Host (`call_extension`), which relays; the
  caller does not know whether the other is compiled or installed.
- **Share a database.** Each extension keeps its own storage; the daemon gives it its data folder.
