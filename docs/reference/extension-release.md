# Publishing an installed extension: the layout of a Release

What a **Source** (a GitHub repository, public or private) publishes for PDO to list and install
(ADR draft « Une extension installée tourne dans son propre process »). The public template
repository, [`Loulen/pdo-extension-template`](https://github.com/Loulen/pdo-extension-template),
builds and publishes exactly this, and its README is the author's guide: rename, build, try locally,
declare capabilities and hooks, publish. The Marketplace reads the layout below.

## Assets

A Release carries, for **each extension** `<id>` the repository publishes, these assets and no
others:

| Asset | Content |
| --- | --- |
| `<id>.manifest.json` | The manifest of the extension at this Release (below). |
| `<id>-<target>` | The executable of one platform. `<target>` is one of the four platforms PDO publishes binaries for: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`. |
| `<id>-ui.js` | The extension's UI bundle, the one its executable serves. |

Every asset name starts with the extension's id, so **one repository can publish several
extensions**: a Release then lists one manifest, one bundle and four executables per extension. The
Release's tag (`v*`) names the publication. Each extension keeps its own `version`, and a Release may
carry an extension whose version did not change. To list a Source, read the `*.manifest.json`
assets of its Releases; each one is one version of one extension.

PDO installs the executable of its own platform under the name `extension` (the file an install
from a folder expects) and does not need the bundle: the executable serves it.

## The manifest

```json
{
  "format": 1,
  "id": "example",
  "name": "Example",
  "version": "0.2.0",
  "description": "A minimal extension: one hook, one route, one screen.",
  "contract": "1.0",
  "capabilities": ["add screens", "serve routes", "read events"],
  "hooks": ["on_event"],
  "readme": "extensions/example/README.md",
  "ui": { "asset": "example-ui.js", "sha256": "…" },
  "executables": {
    "x86_64-unknown-linux-gnu": { "asset": "example-x86_64-unknown-linux-gnu", "sha256": "…" },
    "aarch64-unknown-linux-gnu": { "asset": "example-aarch64-unknown-linux-gnu", "sha256": "…" },
    "x86_64-apple-darwin": { "asset": "example-x86_64-apple-darwin", "sha256": "…" },
    "aarch64-apple-darwin": { "asset": "example-aarch64-apple-darwin", "sha256": "…" }
  }
}
```

| Field | Meaning |
| --- | --- |
| `format` | The layout of this file, `1`. A reader refuses a format it does not know. |
| `id`, `name`, `version` | The extension's `manifest()`: the id names its space (`/ext/<id>/`, its data folder), the version is the crate's. The id is also the prefix of every asset. |
| `description` | One sentence for the list. |
| `contract` | The Version de contrat the extension is built against, `MAJOR.MINOR` (`1.0`, shown « Extension API 1.0 »): the one number the compatibility rule compares with the PDO's. Read it with `ContractVersion::from_str` and judge it with `accepts_contract`, the function the handshake uses; a value that is not two numbers is an unreadable manifest. The rule and how long a major lives: [extension-development.md](extension-development.md#the-contract-version). |
| `capabilities` | The Pouvoirs déclarés, in plain words, which the Marketplace shows before an install (« Capabilities of X »). The core does not enforce them. |
| `hooks` | The hooks of the `Extension` trait the extension overrides. A hook not listed is not called. |
| `readme` | Path of the extension's README in the repository at the Release's tag; the Marketplace falls back to the repository's README. |
| `ui` | The bundle asset and its digest. |
| `executables` | One entry per platform, all four: the asset and its SHA-256 (hex), to detect a corrupt download. |

Each entry of `ui` and `executables` may also carry `"size"`, the asset's size in bytes. The
Marketplace checks a download against the SHA-256, against `size` when it is there, and against the
size GitHub reports for the asset; one mismatch installs nothing.

## What the Marketplace does with a Release

A Source lists the manifests of its latest 30 published Releases (drafts and pre-releases are
skipped). A manifest that does not hold (unknown `format`, an id that is not the asset's prefix, a
digest that is not SHA-256) is reported on the Source and the rest of the Release still lists. When
two Releases carry the same version of an extension, the newer Release wins.

A version is **compatible** unless its id is an extension compiled into PDO, or a word of `pdo ext`;
its `contract` is not one this PDO implements (« Built for an older PDO » / « Built for a newer
PDO »); or `executables` has no entry for the platform of the instance (« No build for this
platform »).

An install downloads the executable of the instance's platform and the UI bundle, checks them,
starts the executable, and compares what it declares at the handshake (id, name, version, contract,
hooks) with the manifest: any difference refuses the install and nothing stays on the disk. An executable that declares no
hooks at all (a kit older than the hooks) is sent every hook and its hooks are not compared.

A Release missing an executable of a platform is not published: the template's workflow fails
instead.

## Where the kit comes from

An extension depends on `pdo-extension-kit` and on nothing else of PDO. The crate is not on
crates.io: the extension's `Cargo.toml` names the PDO repository and a git tag (`tag = "v…"`), or a
commit while no tag carries the kit yet.
