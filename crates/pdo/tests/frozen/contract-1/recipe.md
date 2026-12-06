# The frozen extension of contract 1

A real extension of Version de contrat **1.x**, kept as it was built, so the core's suite keeps
proving that an extension built against this major still runs
(`crates/pdo/tests/extension_frozen.rs`). It is frozen once per **living major** (the guide says how
long a major lives) and never edited afterwards: if the suite fails on it, the change broke the
contract, and the answer is a new major, not an edit of this folder.

## What it is

- `extension.json`: what the extension says and answers over the Canal d'extension, **as raw JSON**
  captured from the kit of the commit named below, never read back through the core's types (a
  renamed field must fail the suite, not be absorbed by it):
  - `handshake`: the manifest, the screen it declares and the hooks it implements (`contract` `1.0`);
  - `hooks`: for each hook, the fields of the daemon's request that the extension **reads**
    (`reads`, JSON pointers) and its raw answer;
  - `host_calls`: the Host calls it makes, raw, and the fields of each answer it reads
    (`answer_reads`).
- `ui.js`: its screen's bundle, verbatim, importing React from the front's import map.
- The executable that plays it, `crates/pdo/examples/frozen_extension.rs`, is a bare speaker of the
  channel (standard library, `axum`, `serde_json`; no type of `pdo-extension-api`), so it cannot
  drift with the API: it serves the files above and calls the Host with them.

## How it was built

- Built at commit `b2127c56` (the story branch with CORE-455 merged), with the kit
  of `pdo-extension-api` 0.52.0, `CONTRACT_VERSION` `1.0`.
- `handshake` and the answers are the `serde_json` of a `Handshake` and of the types the kit's hooks
  answer (`Authorization`, `Attributes`, `DisplayAnswer`), written from a `#[test]` in
  `crates/pdo-extension-api/tests/` that printed them, then deleted:

  ```rust
  let mut ui = UiContributions::bundle("/ext/frozen/ui.js", 19)
      .contribute(UiContribution::page(UiLocation::TopbarEnd, "home", "Frozen", "Home"));
  ui.contributions = ui.catalogue();
  ui.slots.clear();
  println!("{}", serde_json::to_string_pretty(&Handshake { channel: CHANNEL_VERSION,
      manifest: Manifest::new("frozen", "Frozen", "1.0.0"), ui: Some(ui), cli: None, routes: true,
      skills: vec![], hooks: Some(vec![Hook::Authorize, Hook::OnCreate, Hook::OnEvent,
      Hook::DisplayName]), contract: Some(CONTRACT_VERSION) })?);
  ```

- `reads` are the fields the kit's request types (`AuthorizeRequest`, `CreateRequest`,
  `ActorRequest`, `EventRequest`) carry, i.e. what any extension of this major may rely on.

## Freezing the next major

When `CONTRACT_MAJOR` goes to N+1 and a transition begins (`OLDEST_ACCEPTED_MAJOR` = N):

1. keep this folder, untouched: major 1 lives until the major after next;
2. on the last commit of major N, capture a new folder `contract-N+1/` the same way (the commit and
   the kit version go in its own `recipe.md`);
3. add it to `FROZEN` in `crates/pdo/tests/extension_frozen.rs`;
4. when major N stops being accepted (`OLDEST_ACCEPTED_MAJOR` > N), delete `contract-N/`; the suite
   then proves the refusal instead (`extension_contract.rs`).

## Installing it by hand

The suite installs it with a launcher that sets `FROZEN_DIR`. To try it in a running PDO:

1. `cargo build -p pdo --example frozen_extension`;
2. make a folder `frozen/` holding an executable named `extension` (the launcher is always called
   that) which is a script running
   `FROZEN_DIR=<absolute path of this folder> exec <path of the built example>`; nothing else is
   needed, the install reads no `extension.json`;
3. `pdo ext install --file frozen/`.
