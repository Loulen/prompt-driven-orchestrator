# Publishing an installed extension: the Index de Source

What a **Source d'extensions** publishes for PDO to list and install (ADR draft « Une Source
d'extensions publie un Index, le core ne balaie plus les Releases »). A Source publishes **one
file, its index**, and the files it points to. PDO reads the index and nothing else: it does not
read GitHub Releases, and a Source that is not on GitHub works the same.
[`Loulen/pdo-extensions`](https://github.com/Loulen/pdo-extensions), the repository of PDO's open
source extensions, is a Source built this way (see *Publishing*); its never-published
`extensions/example/` is the author's starting point, and
[extension-development.md](extension-development.md#start-from-the-example) gives the steps to take
it out into one's own repository.

## A Source

An Administrator adds a Source as one of:

| Form | Where PDO reads the index |
| --- | --- |
| `owner/name`, or `https://github.com/owner/name` | **`pdo-index.json` at the root of the repository's default branch.** A public repository is read from `raw.githubusercontent.com`, which has no API quota. A private one, added with a token, is read through GitHub's API with that token. |
| The `https://` address of an index | That address, as it is: any host, any file name. |

Anything else is refused, with a sentence that says what is accepted: `http://` to another machine (« Only https
addresses »), `ftp://`, a word. A Source given by its address is shown without the `https://`.

The token of a private Source is presented to **the host that serves the index** (for a private
GitHub repository: GitHub's API, `api.github.com`) and to no other host. A file the index places on
another host is downloaded without it, so a private GitHub repository gives the API addresses of its
files (`https://api.github.com/repos/<owner>/<name>/releases/assets/<id>` for a Release asset);
PDO asks for their bytes.

## The index

`pdo-index.json` (or the file at the address), UTF-8 JSON, 8 MiB at most:

```json
{
  "format": 1,
  "extensions": [
    {
      "id": "example",
      "name": "Example",
      "description": "A minimal extension: one hook, one route, one screen.",
      "readme": "https://raw.githubusercontent.com/acme/tools/main/extensions/example/README.md",
      "versions": [
        {
          "version": "0.2.0",
          "contract": "1.0",
          "hooks": ["on_event"],
          "adds": {
            "screens": ["Example"],
            "settings_pages": [],
            "commands": [],
            "web_addresses": [],
            "skills": []
          },
          "published_at": "2026-12-05T10:00:00Z",
          "ui": {
            "url": "https://github.com/acme/tools/releases/download/example-v0.2.0/example-ui.js",
            "sha256": "…",
            "size": 48211
          },
          "executables": {
            "x86_64-unknown-linux-gnu": {
              "url": "https://github.com/acme/tools/releases/download/example-v0.2.0/example-x86_64-unknown-linux-gnu",
              "sha256": "…",
              "size": 9120344
            },
            "aarch64-unknown-linux-gnu": { "url": "…", "sha256": "…", "size": 8830012 },
            "x86_64-apple-darwin": { "url": "…", "sha256": "…", "size": 9011200 },
            "aarch64-apple-darwin": { "url": "…", "sha256": "…", "size": 8760321 }
          }
        }
      ]
    }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `format` | The layout of this file, `1`. A reader refuses a format it does not know: the Source shows an error, whatever else the file holds. |
| `extensions[].id` | The extension's `manifest()` id: lowercase letters, digits and `-`, starting with a letter or a digit. It names `/ext/<id>/` and its data folder. Listed once per index. |
| `extensions[].name`, `description` | What the list shows. `description` is one sentence. |
| `extensions[].readme` | The **full address** of the README. The Marketplace reads it with the Source's token if it is on the index's host, and resolves the README's relative links and images against this address. Optional: without it the extension has no README. |
| `versions[].version` | The crate's version. **A version appears once per extension**: a duplicate is an error of the Source. Newest first is not required, PDO orders by number. |
| `versions[].contract` | The Version de contrat the extension is built against, `MAJOR.MINOR` (`1.0`, shown « Extension API 1.0 »): the one number the compatibility rule compares with the PDO's. Read it with `ContractVersion::from_str` and judge it with `accepts_contract`, the function the handshake uses; a value that is not two numbers makes the version incompatible, « Unreadable contract ». The rule and how long a major lives: [extension-development.md](extension-development.md#the-contract-version). |
| `versions[].hooks` | The hooks of the `Extension` trait the extension overrides. A hook not listed is not called. The handshake must declare the same list. Absent: the extension declares none (a kit older than the hooks) and is sent every hook, which the Marketplace says. Each side must match the other: hooks in the index and none at the handshake, or the reverse, refuse the install. |
| `versions[].adds` | What the version adds besides running, by name: `screens`, `settings_pages`, `commands`, `web_addresses`, `skills`. Every key is optional; an unknown key is refused. The handshake must add the same kinds: a screen is a UI contribution in `topbar/start` or `topbar/end`, a Settings page one in `settings` or `settings/page`, commands its `cli`, web addresses its routes, skills its skills. A kind on one side only refuses the install or the update. There is **no free-text capabilities field**: the core writes the powers shown before an install from `hooks` and `adds`. |
| `versions[].published_at` | When it was published, RFC 3339. Optional. |
| `versions[].ui`, `executables` | One entry per file: `url` (a **full** `https://` address: the files may live anywhere, not on the index's host), `sha256` (hex, 64 characters) and `size` (bytes), all three required. `executables` has one entry per platform the version supports, the four PDO publishes binaries for: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`. A platform with no entry is « No build for this platform ». |

An index that does not hold (not JSON, an unknown `format`, a version listed twice, an id or a
digest that is not valid, an address that is not a full `https://` one) is an error **of that
Source**: it shows on the Source, its extensions are not listed, and the other Sources are
untouched.

## What the Marketplace does with an index

A version is **compatible** unless its id is an extension compiled into PDO, or a word of `pdo ext`;
its `contract` is not one this PDO implements (« Built for an older PDO » / « Built for a newer
PDO »); or `executables` has no entry for the platform of the instance (« No build for this
platform »).

An install downloads the executable of the instance's platform and the UI bundle, each from the
address the index gives, and checks them: the size and the SHA-256 the index announces, one
mismatch installs nothing. It then starts the executable and compares what it declares at the
handshake (id, name, version, contract, hooks, the kinds it adds) with the index: any
difference refuses the install and nothing stays on the disk. A difference in what it adds is
named with the labels the Administrator read (« It adds: … (routes). The index announced:
nothing. »). An executable that declares no hooks at all (a kit older than the
hooks) is sent every hook: its index entry must have no `hooks` either, so that the Marketplace
said so before the install. Update, roll back and « update
available » read the same index.

The SHA-256 comes from the index itself: it guarantees the download, not who published it. A Source
that publishes on GitHub should turn on immutable Releases, so a published file does not change.

PDO installs the executable of its own platform under the name `extension` (the file an install from
a folder expects) and does not need the bundle: the executable serves it.

## Publishing

How the files are built and where they live is the Source's choice; the index only gives their
addresses.

`Loulen/pdo-extensions` publishes with **one tag per extension version**, `<id>-v<version>`
(`demo-v0.2.0`), each extension having its own version in its own `Cargo.toml`:

1. The tag is checked before anything is built: the extension exists, it is published (an
   extension with `"publish": false` in its `extension.json`, the example, is never published and
   never in the index), and the tag's version is its crate's. Otherwise the workflow fails.
2. That extension alone is built for the four platforms.
3. A GitHub Release is published **immutable** (the repository's immutable Releases setting is on):
   created as a draft, every file attached (`<id>-<platform>`, `<id>-ui.js` and `<id>.version.json`,
   the version's entry of the index), then published.
4. `pdo-index.json` is **regenerated from the published Releases** (the `<id>.version.json` each
   one carries, the README addressed at the tag so its images resolve) and committed on the default
   branch. The job runs one publication at a time; a Release without an entry (the layout before
   the index) is not listed.

Whatever the Source, a publication writes the new version into the index and commits it; a Source
that publishes from a workflow serializes its publications, because each one rewrites the same
file. An extension absent from the index is not published. The core ships a fixture for its own tests
(`crates/pdo/tests/marketplace.rs`, `FakeSource`) that serves an index and its files from localhost,
and an address Source on this machine (`http://localhost`, `http://127.0.0.1`, `http://[::1]`) is
read over plain http, the one exception to « only https »: the traffic never leaves the machine,
which is how a test or a demo daemon reads a Source served locally. For a GitHub repository served
by such a fake, the daemon reads `PDO_EXTENSION_SOURCE_API` and `PDO_EXTENSION_SOURCE_RAW` (the hosts
of GitHub's API and of its raw files); a real instance sets neither.

## Where the kit comes from

An extension depends on `pdo-extension-kit` and on nothing else of PDO. The crate is not on
crates.io: the extension's `Cargo.toml` names the PDO repository and a git tag (`tag = "v…"`), or a
commit while no tag carries the kit yet. A commit pinned this way must stay reachable: pin a commit of
`main` or of an `integration/*` branch, which merges into `main` without rewriting its commits
(never squashed).

### Release order, when a story changes the kit

Three repositories release in this order:

1. **The core**: the story merges into `main` and is tagged (`make release-bump`, see
   `docs/agents/git-flow.md`).
2. **`Loulen/pdo-extensions`**: its workspace `Cargo.toml` pins the kit on that tag
   (`tag = "v…"` instead of `rev`), `Cargo.lock` follows, and each extension that must run on the
   new contract raises its version and publishes (`<id>-v<version>`).
3. **The Distribution** pins the same tag, then releases.

Until step 1, `Loulen/pdo-extensions` builds against a commit of the story's integration branch.
