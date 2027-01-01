# Extension API reference

What an extension gets from `pdo-extension-api` besides its interface (ADR-0081 and its
amendments; the interface is [extension-ui.md](extension-ui.md)). The crate's rustdoc is the
source of truth for signatures; this page says what each part is for and what goes on the wire.

Version: **0.20.0** (0.17 added the design system of `@pdo/extension-ui`, see
[extension-ui.md](extension-ui.md#the-design-system); 0.19 the Sessions hébergées; 0.20 the
Theme, independent of the mode, and the theme script, see
[extension-ui.md](extension-ui.md#tokens), and in the command field the rank of a group, the
counter of a global Action and the fixed shape of a result's status, see
[extension-ui.md](extension-ui.md#palette); 0.36 the Projet of a Run, `Host::run_project`; 0.37 the names of a Run and its Nodes,
`Host::run_names`, which names an archived Run too since 0.48; 0.38 the worktree of a Run, `Host::run_worktree`; 0.41 the Runners an extension provides, see [Runners](#runners-041); 0.46 an Affectation that waits or refuses, see [A Run that waits, a Run refused](#a-run-that-waits-a-run-refused-046); 0.51 the nodes of each other harness in the Affectation, `AssignmentRequest::harness_nodes`, and the harnesses of a pipeline before its Run exists, `Host::pipeline_harnesses`; 0.53 the model of every agent node, `AssignmentRequest::node_models`, `PipelineHarnesses::node_models`). In 0.x a minor may break; `OLDEST_COMPATIBLE_API_VERSION` names the oldest
version the daemon still runs (`0.1.0`: no minor has broken the wire so far).

## The hooks

An extension implements `Extension`. Only `manifest` is required; every other hook has a neutral
default, and with no extension the daemon behaves as if none existed.

| Hook | Called | Default |
| --- | --- | --- |
| `manifest` | at registration | required |
| `start(context)` | once, before serving (the daemon only, never `pdo service`, below); `context.data_dir`, `context.host` | nothing |
| `identify(request)` | on every request; the first `Some` wins | `None`: the core decides |
| `admit(request)` (0.8) | on a request no extension identified, before any route; the first non-`Admit` wins, a panic refuses | `Admission::Admit` |
| `display_name(actor)` (0.8) | wherever an Actor is shown; the first `Some` wins, a panic is skipped | `None`: shown as without extension |
| `authorize(actor, operation)` | before every mutation of an actor, and every guarded read (0.8, below); the first refusal wins, a panic refuses; also by `pdo service install` / `refresh` / `uninstall`, unstarted (below) | allow |
| `on_create(actor, entity)` | after a creation; attributes prefixed `<id>/` | none |
| `validate_create(actor, kind, value)` (0.9) | before a creation carrying a value for this extension, after the authorization; `Err(reason)` refuses with `400`, a panic refuses | accept |
| `on_create_with_data(actor, entity, data)` (0.9) | in place of `on_create`, with the value the creation carried (`None` without one); a Run's before its first Node; may come twice for the same Run ([below](#the-creation-of-a-run-09)) | `on_create(actor, entity)` |
| `on_event(event)` | off the request path, on the extension's own thread | ignore |
| `routes()` | once; nested under `/ext/<id>/` | none |
| `ui()` | on every `GET /ext` | none |
| `cli()` / `run_cli(invocation)` | `pdo ext <id> …` | no command line |
| `skills()` | once, before `start` (the daemon only) | none |
| `node_env(launch)` (0.8) | at every launch of a Node, agent or script, and at an agent's resume; the first registered wins a name | none |
| `node_preamble(launch)` (0.8) | at every launch of an agent; texts follow in registration order | none |
| `session_env(launch)` (0.13) | at every launch of a session that makes an agent act or runs a script Node: a Node (the core asks this hook, never `node_env` directly), the Pipeline Manager, the support agent, a Session hébergée of kind agent; the first registered wins a name | `node_env` for a Node, none otherwise |
| `session_preamble(launch)` (0.13) | at every launch of an agent session; texts follow in registration order | `node_preamble` for a Node, none otherwise |
| `trigger_suspension(trigger)` (0.8) | at every read of a Trigger and every due tick; the first `Some` wins, a panic suspends nothing | not suspended |
| `git_env(operation)` | at every network git operation the daemon runs for an Actor: the clone of a repository added by its URL, the fetch of New Run, the clone of a Source de skills, the fetch before a Trigger fires; and before a Trigger's guard runs (its dry-run included); the first registered wins a name; since 0.47 the first `hint` given ends the message of a refusal, variables or not | none: the daemon's credentials, a guard as before |
| `guard_ended(end)` | once a guard `git_env` was asked about has ended, whatever its end (passed, skipped, failed, timed out); in registration order, a panic is ignored | nothing |
| `bug_report_destinations(actor)` (0.28) | each time the Bug report window opens, and before a report is sent; in registration order, a panic offers none | none |
| `receive_bug_report(actor, report)` (0.28) | on a blocking thread, for a report sent to one of its destinations; `Err(reason)` reaches the sender, a panic is a failure | a failure |

### Outside the daemon: `pdo service`

Every `pdo service` subcommand builds the binary's extensions too (ADR-0081): their constructors
run and `manifest` is called. `pdo service install`, `pdo service refresh` and
`pdo service uninstall` then ask `authorize` for the local operator: `service` × `create` for the
install (not on `--dry-run`), `service` × `update` for the refresh (not on `--dry-run`; the
one-click Update of a supervised daemon runs it, and a refusal rolls the Update back), `service` ×
`delete` for the uninstall; `pdo service status` asks nothing. Only `manifest` and
`authorize` are called, **never** `start` nor `skills`: no data folder, no `Host`, no async runtime
(the `on_event` thread is started but receives nothing). An extension that refuses for lack of its
state (its database not open) makes `pdo service install` fail on a fresh install.

## Installed extensions

An extension can also run as its own process, installed while the daemon runs
(`pdo ext install --file`, or Settings › Extensions › Installed). The `Extension` trait stays
the same: the **extension kit** (`pdo-extension-kit`) serves it over the channel, so the
extension's `main` is `pdo_extension_kit::run(extension)`.

The channel is HTTP/JSON over Unix sockets in a private folder of the daemon (Linux and macOS):
the daemon creates the extension's socket and hands it to the process as descriptor 3, with a
per-extension secret in `PDO_EXTENSION_SECRET` (sent as `x-pdo-extension-secret`) and the Host's
socket in `PDO_EXTENSION_HOST_SOCKET`. The constants and wire types are in
`pdo_extension_api::channel`:

- `GET /_pdo/handshake` answers a `Handshake`: the channel version, the manifest, the UI
  contributions, the command line and the routes. The daemon judges it (id, contract version)
  before `POST /_pdo/start` gives the data folder.
- `/ext/<id>/…` reaches the extension without its prefix, headers and streamed body unchanged
  (upgrades tunnelled). The Actor the daemon resolved is in `x-pdo-actor` (JSON), the original
  URI in `x-pdo-original-uri`. A path the extension does not serve answers with the
  `x-pdo-no-route` marker, which the daemon turns into its `not_found` body. The process being
  down answers `502 extension_unavailable`.
- The registry changes while the daemon runs: the `/ws` stream carries `{"type":
  "extensions_changed"}`, and `GET /ext` lists the extensions as they are then.
- `GET /installed-extensions`, `POST /installed-extensions` (`{"path"}`),
  `POST /installed-extensions/{id}/restart` and `DELETE /installed-extensions/{id}` are
  Operations outside a Project on the Resource `installed_extension` (`create`, `update`,
  `restart`, `delete`, `purge`), asked to the rights extensions like the core's own. An extension
  is never refused its own `update`, `restart` or `delete`: it cannot lock its own repair out.
- The Marketplace adds the Sources d'extensions and the install of what they publish.
  `GET /extension-sources`, `POST /extension-sources` (`{"repo", "token"?}`; a token makes the
  Source private), `DELETE /extension-sources/{source}`,
  `PUT /extension-sources/{source}/token` and `POST /extension-sources/refresh` (or
  `…/{source}/refresh`), where `{source}` is the Source as one percent-encoded segment
  (`owner%2Fname`), are Operations outside a Project on the Resource `extension_source`
  (`create`, `delete`, `update`, `refresh`); reads are open and never return a token. A Source
  carries `default: true` when the instance listed it as a Source par défaut
  ([below](#the-sources-par-défaut-of-a-distribution)); removing one is the same `delete`.
  `GET /marketplace` lists what the readable Sources publish, `GET /marketplace/readme?source=&id=`
  reads a README, and `POST /marketplace/install` (`{"source", "id", "version", "confirmed"}`) is
  the `create` of `installed_extension`; without `confirmed` it answers `422
  confirmation_required` with the `powers` to show: `{lines, warning}`, each line a `group`
  (`rights`, `does`, `adds`), a `label` of the core, its `origin` (the hooks, or the kind added)
  and `unknown` for a hook the core cannot describe; every version of `GET /marketplace` and every
  extension of `GET /installed-extensions` carries the same `powers`, compiled ones included. The command line has the same gestures:
  `pdo ext source add|list|remove|refresh|token`, `pdo ext available` and
  `pdo ext install <id> --accept-capabilities`, each with `--json`.
- A change of version, an update or a roll back, is `POST /marketplace/update` (`{"source", "id",
  "version", "confirmed"}`), the `update` of `installed_extension` on the extension's id. The
  response is the extension's view (`200`). A roll back, and any change to an extension whose
  handshake declares `authorize`, `identify` or `admit`, and a version whose Capabilities show a
  line the running one does not (each is named), answer `422 consequences_to_confirm` with the
  `consequences` to show until `confirmed`; a version that fails its checks, its handshake or its
  start answers `422 update_refused` and the previous version runs. `DELETE
  /installed-extensions/{id}` asks the same confirmation (`?confirmed=true`) for such an extension.
  `GET /installed-extensions/{id}/data` says what a purge would delete and `DELETE
  /installed-extensions/{id}/data` deletes it (`purge` of `installed_extension`): `409
  extension_installed` while the extension is installed, `404 no_data_kept` when there is none.
  `pdo ext update <id> [--version <v>] [--yes]`, `pdo ext purge <id> [--yes]` and `pdo ext remove
  <id> [--yes]` are the same gestures.

- `POST /_pdo/cli` (a `CliRequest`, a `CliReply`): one `pdo ext <id> …`, with its bytes in
  base64 and its exit code, so a verb works for an installed extension as for a compiled one.
  The handshake's `cli` is what `pdo ext` lists and the interface shows.
- The handshake also carries the extension's **skills**, which cannot depend on `start`. The
  daemon seeds them into the Banque de skills when the process is accepted, like a compiled
  extension's at boot, and removes them with the extension.
- `POST /_pdo/call` (an `ExtensionCall`, a `CallReply`): an Appel entre Extensions the extension
  is the callee of ([below](#the-call-between-extensions)).
- **The Host, in the other direction**: the extension `POST`s a `HostCall`
  (`pdo_extension_api::channel::host`) to `/host/call` on the Host's socket with its secret. The
  daemon runs the method on the Host of the extension **the secret names**: no field of the
  call says who calls, so an extension cannot act under another's id, and a request without a
  known secret, or from an extension that is gone, is refused. The kit's `RemoteHost` implements
  the whole `Host` trait over it, so the methods that return futures, the reads and
  `live_artifact`'s bytes (base64 on the wire) answer what a compiled extension's Host does.
  Called while the daemon stops or the extension is removed, a method fails cleanly: `authorize`
  refuses, the futures answer `503`, the reads answer nothing. `runner_lost`,
  `runner_place_freed`, `runner_capacity_changed` and `set_aside_run` are not carried: a Runner is
  provided by a compiled extension only (`set_aside_run` answers the refusal `set_aside_failed`
  there).

### The Sources par défaut of a Distribution

A Distribution declares its Sources par défaut where it composes its `pdo`, next to the
extensions it compiles: `pdo::Config::with_default_sources`, in the `configure` of
`pdo::main_with_config` (or on the `Config` given to `pdo::serve`). Each is `owner/name` or the
https address of an index. Without the call, the Distribution inherits PDO's,
`pdo::DEFAULT_EXTENSION_SOURCES` (`Loulen/pdo-extensions`); an empty list declares none.

```rust
fn main() -> std::process::ExitCode {
    pdo::main_with_config(extensions, |config| {
        // PDO's Sources par défaut, plus the Distribution's own.
        config.with_default_sources(
            pdo::DEFAULT_EXTENSION_SOURCES.iter().copied().chain(["acme/pdo-tools"]),
        )
    })
}
```

- An instance lists each default once, from the start where its binary first declares it: a fresh
  instance at its first start, an existing one at the start after the update that brings it. It
  installs nothing. The instance remembers the defaults it offered
  (`.pdo/extension-sources/defaults-offered.json`): one its Administrator removed does not come
  back at a restart nor an update; added again by hand, it is an ordinary Source. A default the
  Administrator had already added by hand stays theirs, unmarked.
- A default is read like any Source, when the Sources or the Marketplace are asked for: an
  unreachable one shows its error and blocks nothing, and the daemon starts without network.
- A default that is not a Source refuses the start, with its name.
- `PDO_EXTENSION_DEFAULT_SOURCES` replaces the declared list (`off`: none). It is a seam for the
  demo daemons (`make demo-daemon`, none unless `DEFAULT_SOURCES=1`), the E2E and the smoke test,
  not for an instance. The test suite's daemons list none unless they ask for one.

### The hooks on the channel

Every hook of the trait crosses the channel except `runner_provider`, `runner_transport` and
`runner_private_dirs` (a Runner is provided by a compiled extension only). The daemon posts the hook's request as JSON to
`POST /_pdo/hook/<name>` (`pdo_extension_api::channel::Hook::path`) and reads the answer as JSON;
`on_event` and `guard_ended` answer `204`. The request and answer types are in
`pdo_extension_api::channel` (`AuthorizeRequest`, `CreateRequest`, `ValidateRequest`,
`ValidateAnswer`, `EventRequest`, `TextAnswer`, `ActorRequest`, `DisplayAnswer`, `RequestHead`,
`BugReportRequest`) and the types of the trait that cross it (`Actor`, `Operation`, `Authorization`,
`Admission`, `NodeLaunch`, `SessionLaunch`, `GitOperation`, `GitEnv`, `GuardEnd`, `TriggerRef`,
`BugReport`…) read and write both ways. `crates/pdo-extension-api/tests/hook_wire.rs` fixes their
JSON form.

**Declare the hooks.** The handshake carries `hooks`, the list the extension implements, and the
daemon sends it those and no other. Put `#[pdo_extension_kit::extension]` on the block:

```rust
#[pdo_extension_kit::extension]
impl Extension for Guard {
    fn manifest(&self) -> Manifest { /* … */ }
    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization { /* … */ }
}
```

The attribute writes `Extension::hooks` from the methods of the block (`node_env` also declares
`session_env`, `node_preamble` also `session_preamble`, since the defaults of the second delegate
to the first). Without it the extension declares nothing and is sent every hook; the kit says so on
its standard error when it starts.

**When it fails.** A process that is down, past its deadline, in error or answering nonsense gives
the neutral answer: `authorize` and `validate_create` refuse, `receive_bug_report` fails, every
other hook takes the trait's default. A hook it did not declare never refuses. The deadlines are 1 s
for the hooks of the request path, 2 s for those of a session's launch, `on_event` and `on_create`,
30 s for `receive_bug_report`; past one, the delay is logged with the extension's id and the
extension answers neutral for 3 s without being asked. A process that crashes is started again after
1 s, 2 s, 4 s, 8 s (30 s at most), and stops after 5 crashes in a row, until `Restart`. Restarting
or removing a down extension is permitted whatever its `authorize` would say.

The form of the channel and why is in
the draft ADR « Une extension installée tourne dans son propre process », with the measured cost of a
hook.

## The Manifest

```rust
use pdo_extension_api::{Manifest, ResourceDeclaration};

fn manifest(&self) -> Manifest {
    Manifest::new("test", "Test", env!("CARGO_PKG_VERSION"))
        .with_resource(
            ResourceDeclaration::new("note", "Notes", ["create", "update", "delete", "archive"])
                .described("The notes of a folder"),
        )
}
```

- `id`: lowercase ASCII letters, digits and `-`, unique among the loaded extensions. It prefixes
  the extension's routes (`/ext/<id>/`), its attributes (`<id>/<key>`), its Ressources
  (`<id>/<kind>`) and its data folder.
- `api_version`: the version of the API it was compiled against (`requiring_api` to override). Checked for a compiled extension only; an installed one is judged by the Version de contrat (`CONTRACT_VERSION`, `check_contract`, see [extension-development.md](extension-development.md#the-contract-version)).
- `resources` (0.8): the Ressources the extension owns, its `ResourceKind::Extension { extension,
  kind }`. Each has a `kind`, a `label` (plural, as the interface shows it), a one-line
  `description` and the names of its `verbs`. The core adds them to the catalogue.

## The Operation

Every mutation is described by an `Operation`: a resource, a verb, a target, and the Projets it is
in. So is every read the core guards (0.8, CORE-5, below).

```json
{ "resource": "run", "verb": { "action": "rename_run" }, "target": "20261005-181858-e816357",
  "projects": ["prj_8f2c"] }
```

- `resource`: the wire name of a `ResourceKind`: one of the core's (`run`, `node`, `project`…, the
  list is `ResourceKind::CORE`) or `<extension>/<kind>` (`test/note`).
  `ResourceKind::from_wire_name` reads one back.
- `verb`: `"read"` (0.8), `"create"`, `"update"`, `"delete"`, or `{"action": "<name>"}`.
  `Verb::name` gives the bare name the catalogue lists (`"fire"`).
- `target`: the id of the entity acted on, `null` for a creation. A node is `<run>/<node>`, a
  review comment `<run>/<comment>`.
- `projects` (0.8): the ids of the Projets the Operation is in, without duplicates; empty: **out
  of any Projet**.
- `place` (contract 1.10, `Operation::place`, a `Place`): where the terminal of the Shell de run it
  opens runs, `"container"` (its Run is sandboxed) or `"machine"`. Given on `session` × `create`,
  and on `attach`, `take_control` and `read` of that shell; absent (`None`) on every other
  Operation. Refuse on a value that is there, never on its absence; the default allows. With
  `"machine"` refused, « Open shell » is greyed on a Run without Sandbox and still opens in the
  container of a sandboxed one.

The core fills `projects` for its own Operations:

| Resource | Projets |
| --- | --- |
| `run`, `node` | the Projet recorded on the Run at its launch (ADR-0087); a creation: the Projet it names (`project_id`), else the parent Run's for a Run created from a node session, else none |
| `session` | the Projets of the session's Run (node, manager, run shell), or the Projet of a Session hébergée; the Agent de support is in none |
| `review_comment` | the Projets of the Run in its target |
| `project` (targeted) | that Projet |
| `repository` (`fetch`, `fast_forward`) | every Projet the repository is a member of |
| `repository` × `create` | a repository made for a Projet (`POST /repos/clones`, `POST /repos/create` with a `project_id`): that Projet; without one, none |
| `repository` × `read`, targeted by the repository's path | a repository brought into a Projet (`POST /projects/{id}/members`, the members of `POST /projects`): one of the Projets it is a member of, asked in each until one allows; a path in no Projet is the disk's read (no target, in none) |
| `trigger` (0.11) | the Projet the Trigger launches its Runs in (`project_id`); none without one. An edit moving it to another Projet is asked, and announced applied, in each |
| `page_mount` | a mount asked from a node session: the Projet of that session's Run; any other mount: the Projet it names (`project_id`), else none. A read or an unmount (targeted by the page's name): the Projet the mount is in, whoever asks |
| everything else | none |

Adding a repository to a Projet is judged in that Projet, never on the disk: a clone or a new
empty repository made for a Projet asks `repository` × `create` there and `project` × `update` on
it. A folder of the caller's choosing (a clone's `path`, a `parent` other than the clones folder)
asks the disk's read. A folder already a member of other Projets (a clone reused, an empty folder
taken) is taken only by who may read it in one of them, and a repository already there that a new
empty one would take as it is is judged as a repository brought in (above). Who asked for a clone
follows it: reads and cancels it.

A Run, its nodes, sessions and review comments are in one Projet at most: the one recorded at
its launch, never recomputed when a Projet's members change. A repository may be a member of
several Projets; it is matched to a Projet's member verbatim, then without trailing `/` or `.`,
then resolved on disk: `/repo/` or a link to `/repo` is in the Projets of `/repo`. An extension
fills `projects` for its own Ressources (`Operation::in_projects`), with as many Projets as its
entity belongs to. **An extension never works out a Projet from a repository**: it reads
`operation.projects`. When the Projets cannot be read, the core logs it and the Operation is in
none.

An `Operation` also reads back from this wire form (`Deserialize`; `target` and `projects` may be
omitted): the form the question of authorization receives.

## The reads

The core asks `authorize` before it serves these reads (0.8, CORE-5), with the verb `read`:

| Read | Operation | Refused |
| --- | --- | --- |
| `GET /runs`, `/runs/reapable`, `/runs/costs`, `/runs/{id}/children` | `run` × `read`, targeted, per Run listed | the Run is absent |
| a Run de session in any of these reads, `/runs/{id}…` and the Stats included (1.16) | `session` × `read` on its session, in its Projet, in place of `run` × `read`: the same as `GET /sessions/{id}/hosted` | as for a Run |
| `GET /disk/health`, and so `pdo disk` (CORE-396) | `instance_settings` × `update`, no target, for the figures; then `run` × `read`, targeted, per Run listed | refused `instance_settings` × `update`: only `level`, `thresholds` and `measured_at` (no `filesystems`, no `runs`, no `runners`); refused `run` × `read`: the Run is absent |
| any `GET /runs/{id}…` (detail, events, nodes, artifacts, diff, review comments, a node's pane…) | `run` × `read` on `{id}` | `403` `operation_refused` |
| `/ws` | `run` × `read`, per Run a message is about (its events, `run_forgotten`, `operation_applied` on it or its nodes, its creation included), per connection (answer kept 5 s) | the message is not sent to that connection; a `trigger_fired` is sent without its `run_id` |
| `GET /projects` | `project` × `read`, per Projet | the Projet is absent |
| `GET /projects/{id}` | `project` × `read` | `403` |
| `GET /fs/browse` (the loupe, the explorers) | `repository` × `read`, no target, in no Projet | `403` |
| `GET /repos/clone-target` (a repository added by its URL) | with a `project_id`: `repository` × `create` in that Projet and `project` × `update` on it; without one: `repository` × `read`, no target, in no Projet | `403` |
| `GET /repos/clones`, `/repos/clones/{id}`, `DELETE /repos/clones/{id}` | none for the clones the caller asked for (started or joined); the others: `repository` × `read`, no target, in no Projet (and, to cancel one, `repository` × `create` in no Projet) | the clone is absent, or `404` as an unknown one |
| `GET /runs/presences` (0.12) | `run` × `read`, targeted, per Run listed | the Run is absent |
| `/ws`, a Presence (0.12) | `run` × `read` on the Run a `presence_arrived` or `presence_left` is about, per connection (answer kept 5 s) | the message is not sent to that connection |
| `GET /repos/recent` (the New Run prefill) | `run` × `read` on the last Run of each repository, in the repository's Projet | the repository is absent |
| `GET /triggers` (0.11) | `trigger` × `read`, targeted, per Trigger listed, in the Projet it launches its Runs in | the Trigger is absent |
| `GET /triggers/{id}`, `/triggers/{id}/fires` (0.11) | `trigger` × `read` on `{id}` | `403` `operation_refused` |
| `GET /stats/overview`, `/stats/cost`, `/stats/performance` (0.26), and so `pdo stats` | `run` × `read` per Run of the log, in the Projet recorded at its launch (the filter of `GET /runs`); `trigger` × `read` per Trigger, in its Projet | the Run is not counted, nor the Projet's name it would bring; the Trigger's fires are not counted, nor the Trigger among the enabled ones |
| `GET /pipelines`, `/pipelines/{id}…` (its YAML, versions, document, shared draft) (0.26) | `pipeline` × `read`, no target, in no Projet | `403` |
| `GET /library` (0.26) | `library_entry` × `read`, no target, in no Projet | `403` |
| `GET /settings/agent-profiles…` (0.26) | `agent_profile` × `read`, no target, in no Projet | `403` |
| `GET /settings/skills…` (0.26) | `skill` × `read`, no target, in no Projet | `403` |
| `GET /settings/skill-folders…` (0.26) | `skill_folder` × `read`, no target, in no Projet | `403` |
| `GET /settings`, `/settings/provisioning` (0.26), `/settings/env` | `instance_settings` × `read`, no target, in no Projet | `403` |
| `GET /audit` (0.26) | `audit` × `read`, no target, in no Projet | `403` |
| `/ws`, about a Trigger (0.11) | `trigger` × `read` on the Trigger a message is about (`trigger_created`, `trigger_updated`, `trigger_deleted`, `trigger_fired`, `operation_applied` on it), in its Projet, per connection (answer kept 5 s) | the message is not sent to that connection |
| `/ws`, an extension's event guarded by a read (0.11) | the read the event carries (`ExtensionEvent::guarded_by`), per connection (answer kept 5 s) | the event is not sent to that connection |
| `GET /pages` | `page_mount` × `read`, targeted, per page listed, in the Projet the page is in | the page is absent |
| `GET /pages/{name}`, `/pages/{name}/…` (the page and its files) | `page_mount` × `read` on `{name}`, in its Projet | `403` `operation_refused` |
| `/ws`, an `operation_applied` on a page mount | `page_mount` × `read` on the page (untargeted for a mount), in the Projets of its Operation, per connection (answer kept 5 s) | the message is not sent to that connection |
| `WS /sessions/{id}/pty` (a terminal) | the Garde de pilotage of a Session hébergée, when it has one; then `session` × `attach` on `{id}`; refused, `session` × `read` on it | guard refused: `403`, no read-only terminal; `attach` refused, `read` allowed: the terminal opens read-only (below); both refused: `403` |
| `GET /sessions/{id}/pty/access` (how the terminal would open) | the same as `WS /sessions/{id}/pty`, without opening it | the same refusal; allowed: `{"access": "drives"}` or `{"access": "read_only", "sentence"}`, or `404` for a session with no terminal (not on this daemon's tmux, and not a Run's) |
| `/ws`, an `operation_applied` on an extension's Ressource (0.11) | `<extension>/<kind>` × `read` on the entity it is about (its target, or the entity a creation made), in the Projets of its Operation, per connection (answer kept 5 s) | the message is not sent to that connection |

A read is in the same Projets as the gestures on its entity: a Run's in the Projet of its primary
repository, a Trigger's in the Projet of its target repository, a Projet's in itself. The actor is the one `identify` found: on `/ws`, the one of the
upgrade request. A read is never announced as `operation_applied`, and a refusal is logged at
`debug` only. Without extension nothing is asked: the lists are served as before.

**A page has an owner and a Projet.** A page mounted from a node session is in the Projet of its
Run and its owner is the Run's creator; any other is in the Projet `pdo page mount --project`
names (none without it) and its owner is who mounted it. Its owner unmounts it without being
asked, and `POST /authorize` answers `allow` to them; anyone else (an agent of its Run included) is asked `page_mount` × `delete` in its Projet.
Pages mounted before take the Projet and the creator of their Run at the daemon's start, if it
has them.

**A terminal watched read-only.** An Actor allowed `session` × `read` but refused `session` ×
`attach` connects to the terminal all the same, read-only: it receives the output, its
keystrokes are dropped, it never drives the terminal and never takes control of it (its
`take_control` is not even asked). Its `role` frames carry `read_only`, the refusal's
`sentence`, which the interface shows. Its rights are read again at its next connection. One
exception: an Actor the [Garde de pilotage](#a-garde-de-pilotage) of a Session hébergée refuses
gets no terminal at all, read-only included, whatever `session` × `read` answers.

**A refused terminal says why.** A browser reads neither the status nor the body of a refused
WebSocket upgrade. When the PTY ends before it opened, the interface asks
`GET /sessions/{id}/pty/access`, which runs the same checks without opening anything, and
shows the refusal's sentence over the empty terminal (a concealed refusal, `404`: « This terminal
is not available to you. »), without the window nor the import buttons. A refused window
(`POST /sessions/{id}/attach`) says its sentence in a toast.

**Refuse a read on its resource and verb.** An extension that refused every Operation whatever its
verb now hides the Runs and the Projets too, and since 0.26 the shared configuration: the
pipelines, the library, the agentic profiles, the skills, the instance settings and the audit
journal.

### A concealed refusal (0.26)

A refused read of one entity says the entity exists: a `403` with a sentence about its Projet,
where an id nobody knows answers `404`. A refusal marked **concealed** says nothing: on a read of
one entity, the core answers exactly as for an id it does not know, the same status and the same
body.

```rust
fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
    Authorization::deny("not a member of the Projects of this Run")
        .saying("You can't see this Run.")
        .concealed()
}
```

- It applies to the reads of one entity: a Run and everything under `GET /runs/{id}…` (its nodes,
  their pane, its artifacts, its review comments…), `pdo run status|events`; a Trigger and its
  fires; a Session hébergée (its detail, events, live artifacts, terminal zoom). Elsewhere (a list,
  a mutation, a read of the shared configuration), a concealed refusal is an ordinary one: a list
  leaves the entity out, a single read of something else answers `403` with the sentence.
- An id the core does not know is asked in no Projet. An extension that conceals the entities of a
  Projet from a caller should conceal its refusals in no Projet from that caller too, or the
  difference between `403` and `404` says which ids exist.
- Without the mark, nothing changes: the readable `403` stays. A caller who knows the Projet
  (a Member missing one right) is better served by the sentence.
- On the wire, a concealed decision of `POST /authorize` adds `"concealed": true`. `Denied` carries
  `concealed` too (`Denied::concealed()`, `Denied::is_concealed()`); its `403` body is unchanged.
- In the core, a read of one entity asks `authorize_entity_read`, which answers
  `EntityRead::Shown` or `EntityRead::AsUnknown`.

**Breaking (0.26).** `Authorization::Deny` and `Denied` gain the field `concealed: bool`: a pattern
`Authorization::Deny { reason, sentence }` becomes `Authorization::Deny { reason, sentence, .. }`,
a literal `Denied { reason, sentence }` becomes `Denied::new(reason).saying(sentence)`.

### The question of authorization

```http
POST /authorize
{ "operations": [
    { "resource": "repository", "verb": "read" },
    { "resource": "run", "verb": "create", "projects": ["prj_8f2c"] },
    { "resource": "run", "verb": "read", "target": "20261005-181858-e816357" } ] }
```

```json
{ "decisions": [
    { "decision": "deny", "reason": "only an administrator browses the disk",
      "sentence": "You can't browse the disk. Ask an administrator." },
    { "decision": "allow" },
    { "decision": "allow" } ] }
```

Whether the caller may run each Operation, in order, **without running any**: nothing changes,
nothing is announced. An Operation that names no Projet is placed where the core places its own: a
targeted `run` or `node` in the Projet of its Run, a targeted `project` in itself, a targeted
`trigger` (any verb: `update`, `delete`, `fire`…) in the Projet of the Trigger (0.26), a `page_mount`
creation asked from a node session in the Projet of its Run and a targeted `page_mount` read or
deletion in the Projet of the mount. At most 500
Operations per question; an unreadable one answers `400` `invalid_question`. Without extension,
every decision is `allow`. The core's UI asks it to grey the gestures the caller may not make,
their tooltip saying the refusal's `sentence`, and to leave out of the New Run form the Projets a
Run may not be created in (`extension-ui.md`, `run/new`); an extension's UI may ask it too.

### A refusal a person can read (0.23)

A refusal carries two texts. `reason` is the technical cause, for a caller that is not a person: a
log line, an agent's diagnosis. `sentence` is what a person reads: what they cannot do and who can
grant it, never the extension's own vocabulary (« You can't change Runs in Project Checkout. Ask an
administrator of Checkout. »). The extension that refuses gives the sentence; without one, the core
says `GENERIC_REFUSAL` (« You don't have the rights to do this. »).

```rust
use pdo_extension_api::{Authorization, Denied};

fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
    Authorization::deny("the test rules refuse this gesture")
        .saying("You can't change Runs in Project Checkout. Ask an administrator of Checkout.")
}
```

- `Authorization::Deny { reason, sentence: Option<String> }`; `Authorization::deny(reason)` refuses
  without a sentence, `.saying(sentence)` adds one. `Denied` carries the same two fields
  (`Denied::new(reason).saying(sentence)`), and `Authorization` and `Denied` convert into each
  other.
- `Denied::sentence()` is the sentence a person reads (the extension's, else `GENERIC_REFUSAL`);
  `Denied::for_an_agent()` is that sentence followed by the reason in parentheses, what an agent
  or a command line prints.
- The `403` body of every refusal holds both: `{"error": "operation_refused", "message":
  "operation refused: <reason>", "reason", "sentence"}`, and each decision of `POST /authorize`
  that refuses holds `reason` and `sentence`. `Denied::from_body(&json)` reads a refusal back
  from a body, `None` for any other.
- The core's UI shows only the sentence: a greyed gesture's tooltip, a refusal's toast or error
  line. `pdo` prints `<sentence> (<reason>)` on stderr.

**Breaking (0.23).** `Authorization::Deny` and `Denied` gain the field `sentence`: a pattern
`Authorization::Deny { reason }` becomes `Authorization::Deny { reason, .. }`, a literal
`Denied { reason }` becomes `Denied::new(reason)`, a literal `Authorization::Deny { reason }`
becomes `Authorization::deny(reason)`.

## The Host

`context.host` (an `Arc<dyn Host>`) is how an extension runs its **own** mutations through the
core's mechanisms (amendment #34):

- `authorize(actor, operation)`: every extension's `authorize`, the caller's included; answer a
  refusal with `Authorization::into_result()?`, a `403` `operation_refused` that keeps the
  refusing extension's sentence.
- `on_create(actor, entity)`: the attributes the other extensions stamp; the extension stores them.
- `publish(ExtensionEvent)`: broadcast on `/ws` and to the other extensions. An event
  `guarded_by(read)` (0.11) reaches only the `/ws` connections whose Actor may run that read
  (below); the other extensions receive it whatever the guard.
- `applied(OperationApplied)`: tell the core that an authorized mutation succeeded.
- `catalogue()` (0.8): the catalogue of the Ressources, below.
- `display_name(actor)` (0.8): how an Actor shows, the first extension that names it (the
  caller's included); `None` when none does.
- `create_run(actor, NewRun)` (0.9): create a Run on behalf of `actor`, as `POST /runs` does for
  that caller (below); answers its id or the refusal (`RunNotCreated`: status, message, body). The
  Run may say where it comes from, its [Provenance](#the-provenance-of-a-run-an-extension-creates).
- `project_name(project_id)` (0.11): the name of a Projet (`"P1"`), or `None` for an id the core
  does not know. Synchronous and quick: call it from your own `authorize` to name the Projet in a
  refusal's reason. The core reads the Projets once before it serves and again at each change, so
  the name follows a renaming before the change is announced; a deleted Projet has none.
- `run_project(run_id)` (0.36): the Projet the Run was launched in, the `project_id`
  `GET /runs/{id}` shows; `None` for a Run the core does not know (or forgot) and a Run launched
  in no Projet. Synchronous and quick: call it from your own `authorize` to place an Operation on
  a Run in the Run's own Projet rather than in the one a client names. The Projet of a Run never
  changes (ADR-0087): the core reads them from the Runs before it serves and records each new
  Run's before the Run is announced; a forgotten Run has none.
- `presences(run_id)` (0.12): the Actors who have the Run open in a browser right now, by order
  of arrival ([Presences](#presences-012)); empty for a Run nobody has open or the core does not
  know. Synchronous and quick.
- `run_cost(run_id)` (0.12): the cost of the Run, the one its Info tab shows, read on demand from
  its sessions: `RunCost { usd, partial, unpriced_models, uncosted_harnesses }`, `usd` `None`
  when unknown (show « — », never `0`), `partial` when a model without a price was left out (a
  lower bound), `uncosted_harnesses` the harnesses without a cost source that make it unknown.
  `None` for a Run the core does not know; the breakdown by harness the Info tab may add is not
  part of it. For a Run that has child Runs, `tree` (`RunTreeCost`) carries its tree cost, the one
  its Info tab shows: `total` (this Run and every descendant, archived ones included), `parent`
  (this Run alone, the same as `usd`), `children` (every descendant), `descendants` (how many) and
  `by_depth` (`RunDepthCost { depth, runs, cost }`, the direct children at depth 1). Each amount
  follows the rules of a `RunCost`: one descendant without a cost makes every sum it belongs to
  unknown, one lower bound makes them lower bounds. `tree` is absent for a Run without child Run. Await it from a route or a task. An extension that
  aggregates costs reads them so, without reading the transcripts.
- `run_names(run_id)` (0.37): how people name the Run and its Nodes, `RunNames { name, nodes }`:
  `name` is its display name (its `name`, else its Pipeline's name), `nodes` the name of every
  Node its pipeline names, by Node id (the `node_defs` of `GET /runs/<id>`; a Node without a name
  is absent, show its id). An archived Run is named too (0.48), though `GET /runs` no longer lists
  it: an extension names a Run it reads about long after its end. `None` only for a Run the core
  does not know and a forgotten one: show the ids then. Synchronous and quick, from memory: the
  core loads the names from the Résumés de Run before it serves and keeps them at each start,
  renaming and archiving of a Run, before the event is announced; a forgotten Run's names are
  dropped. The memory this holds is one entry per Run of the log, under 1 KiB each, measured on
  the largest entry of a real instance (ADR-0125). It
  asks no Actor: hiding a Run's name from who may not read it (`run` × `read`) is the extension's
  job. A command line (`pdo ext <id> …`) names the Runs
  so, without the core's HTTP.
- `run_worktree(run_id)` (0.38): where the files of the Run are, `RunWorktree { path, branch,
  present }`: `path` the absolute folder of the worktree of its primary repository (the one its
  Nodes write into, `<target repo>/.pdo/runs/<id>/worktree`), `branch` the Run's branch
  (`pdo/run-<id>`), `present` whether that worktree is on disk. A live Run, or a finished one not
  archived, answers it present; an archived Run answers it absent (`present: false`: the archive
  deleted it, read nothing from `path`); `None` for a Run the core does not know and a forgotten
  one. Secondary repositories are not part of it. Synchronous and quick, from memory (loaded from
  the Résumés de Run before the core serves, kept at each start, renaming and archiving of a Run,
  before the event is announced) and one look for the worktree's `.git` on disk: an extension may
  call it from its own `authorize`, to refuse a gesture on an archived Run. `present` is also
  `false` in the instant between a Run's start and the creation of its worktree, and when the
  folder is gone from disk. It asks no Actor: whether the Actor
  may read the Run (`run` × `read`) is the extension's job. An extension that shows or edits a
  Run's files finds them so, without knowing the core's layout.
- `pipeline_harnesses(actor, HarnessesQuery)` (0.51): the harnesses a Run would launch, read
  before it exists, for a preview (a refusal shown before New Run is sent, a dry run of the
  Affectation). `HarnessesQuery { pipeline_id, project_id, harness, agent_choice }` names the
  pipeline of the library and the choices of the creation, as `POST /runs` takes them
  (`agent_choice` is a `RunAgentChoice`, `{"mode": "profile", "profile_id"}` or `{"mode":
  "custom", "harness", "model"?, "effort"?}`). The core resolves them for `actor` as it resolves
  the Run `actor` creates so: each agent node over its own Agent and the harness it pins, then the
  Run's choice, the Projet's, the Défaut of `actor`, the instance's, the agentic profiles read
  where they are named. The answer, `PipelineHarnesses { harness, harnesses, harness_nodes, node_models }`,
  is what the Affectation of that Run would carry (`AssignmentRequest`, see
  [Runners](#runners-041)). Nothing is created and no provider is asked. It refuses what `actor`
  may not see: `pipeline` × `read` (as `GET /pipelines/<id>` asks it, in no Projet), then `project` × `read` on the Projet it
  names; a refusal that conceals answers `404`, as an unknown pipeline or Projet does, another
  `403` with its sentence (`HarnessesUnread { status, message }`; `400` without a pipeline, `500`
  for a pipeline that does not parse). An id that is not a plain name of the library (`../x`) is
  unknown. Name the Projet: a creation that names none infers it from its repository, a preview
  has no repository; a Projet that no longer exists is unknown (`404`), where a creation launches
  in no Projet. `HarnessesQuery` reads back from its wire form, for a route that previews. Reads the pipeline and the settings: await it from a route or a task. By default and
  with the `NeutralHost`, `503`. An extension that names the node a Runner cannot carry reads it
  so, without reading the pipeline's file or its schema. The core's test extension answers it at
  `POST /ext/test/pipeline-harnesses`.
- `public_url()` (0.40): the instance's Public URL, the address at which people open this PDO,
  to write absolute links into the app (`format!("{url}/{}", run_link(id))`). An origin with its
  scheme, `http(s)://host[:port]`, without a trailing `/`. The core resolves it as for the agents
  and the pages: the stored setting (`public_url`, Settings or `pdo settings set`), else
  `PDO_PUBLIC_URL`, else the address of the machine where the daemon listens. Read again at each
  call: a changed setting is answered at the next one, without a restart, so do not keep it. Await
  it from a route or a task; from `run_cli`, drive it with `tokio::runtime::Handle::block_on`. By
  default and with the `NeutralHost`, `DEFAULT_PUBLIC_URL` (`http://localhost:5272`). The core's
  test extension answers it at `GET /ext/test/public-url` and `pdo ext test public-url`.
- `session_cap()` (unversioned yet): the instance's effective session cap, the bound on the live
  sessions of the daemon's machine that its admission applies: the stored setting (`session_cap`,
  Settings or `pdo settings set`), else `PDO_SESSION_CAP`, else the core's default. Read again at
  each call: a changed setting is answered at the next one, without a restart, so do not keep it.
  Read-only: the settings API (`PUT /settings`) writes it. The daemon reads it on its own runtime:
  await it from a route, a task, or a runtime of the extension's own (a thread that polls it).
  `None` by default, with the `NeutralHost`, and from a daemon that has not wired its settings yet.
  The core's test extension answers it at `GET /ext/test/session-cap`.
- `impose_sandbox(Option<SandboxFloor>)` (contract 1.8): pose the **floor** under the Sandbox
  of the Runs the embedded Runner executes, or lift yours (`None`). For an extension that keeps
  data on the daemon's machine and needs its Runs' agents away from it:
  [Imposing the Sandbox](#imposing-the-sandbox-contract-18).
- `harness_versions()` (unversioned yet): the versions of the harnesses, `HarnessVersions { host,
  runners }`, each a map harness name -> the first line its binary printed for `--version`
  (`"claude": "2.1.355 (Claude Code)"`), a harness not installed (or that never answered) absent.
  `host` is the daemon's machine, probed as for the pickers (the embedded and the declared
  harnesses, each version checked again at most once a minute, in the background of a read).
  `runners` holds, by `RunnerId`, what each provided Runner last declared: see
  [Runners](#runners-041), « Its harnesses are declared ». A Runner that declares none (a `pdo
  runner` of an earlier build, or one whose first probe has not ended) is absent, never an error:
  `HarnessVersions::runner(&id)` answers `None`. A lost Runner keeps its last declaration. Compare
  the versions as text, or parse them yourself. Await it from a route or a task. Empty by default,
  with the `NeutralHost`, and from a daemon that has not wired its contexts yet. The core's test
  extension answers it at `GET /ext/test/harness-versions`.
- `runs(actor, RunPeriod)`, `run_events(actor, run_id)`, `run_steering(actor, run_id)` (0.45):
  the history of the Runs, derived at each read from the event log and the transcripts, for an
  extension that builds a historical view without accumulating `on_event`
  ([The history of the Runs](#the-history-of-the-runs)).
- `run_merge_state(run_id)` (0.45): the **État de fusion** of the Run, read in git at each
  call and stored nowhere. `RunMergeState { run_id, status, merged_at, archived, repos }`, one
  `RepoMergeState { repo, source_branch, status, merged_at, reason }` per repository where the Run
  has commits since its fork point (the primary first, then each writable secondary; a read-only
  one takes no commit and is left out). A repository is `merged` when its source branch (the one
  the Run forked from, as the local repository has it: a merge done on a forge counts once that
  branch is updated locally, a remote source branch (`origin/main`) once it is fetched; the
  repository's checked-out branch for a Run that named none) holds
  the work: by ancestry (a merge commit, a fast-forward), else by patch equivalence (`git patch-id
  --stable`: a squash commit carrying the whole work, or after a rebase an equivalent commit for
  each of the Run's). `merged_at`, the **Date de fusion**, is the commit date (RFC 3339, UTC) of
  the first commit that integrated it: the merge commit, the equivalent commit (the last one after
  a rebase), or the Run's head after a fast-forward. A repository is `unreadable`, with its
  `reason`, when git cannot tell (the repository gone, its source branch or the Run's head not
  found): never read it as `not_merged`. The Run's `status` takes its repositories together:
  `no_deliverable` without any (a grilling, a spec, a Run sans dépôt, which has no git at all),
  `not_merged` as soon as one is, else
  `unreadable` as soon as one is, else `merged` at the latest of their dates. `archived` says the
  Run is rangé: archived, its worktree and branch cleaned. Its Fusion stays readable: the archive
  keeps the head the Run had in each repository (`RunArchived`'s `payload.heads`), and the head
  of a Run archived before that is its last delivery's. Its commits stay readable while git keeps
  them: once collected (a Run never merged, or squashed, cleaned weeks ago), the repository is
  `unreadable`; so is a secondary repository whose head is lost (its snapshot gone before an
  archive kept it), since PDO does not deliver secondaries. The Run's branch is read in its
  repository and its snapshots in the run dir it froze (under the Racine des Runs, if any); a Run
  on a provided Runner is read in the daemon's mirror, which follows the branch the Runner pushes
  (its secondaries' commits do not come back to the daemon: read at their pin). The archive reads
  the heads before the Runner removes the Run's workspace. `None` for a Run the core does not know (or forgot). Costly (a few `git`
  processes per repository, the patches of what the source gained since the fork): await it from
  a route or a task, never from a hook. It asks no Actor: hiding a Run from who may not read it
  (`run` × `read`) is the extension's job. Read-only, it changes nothing (ADR-0012).
- `triggers_changed()` (0.11): the suspensions of the Triggers changed for a cause outside a
  Trigger's mutation, one the extension holds itself. The core announces
  `{"type": "trigger_updated"}`, without `trigger_id`, and the list of the Triggers reads them all
  again (below). The interface also asks again which gestures on the Runs it may show: call it
  when an Actor's rights change, so that an open view follows without reloading.
- `open_session(actor, OpenSession)`, `hosted_session(key)`, `hosted_sessions()`,
  `terminate_session(actor, key)`, `relaunch_session(actor, key)`,
  `configure_session(actor, key, HostedConfig)`, `zoom_session(actor, key, zoom)`,
  `type_in_session(actor, key, text)`, `forget_session(actor, key)`, `live_artifacts(key)`,
  `live_artifact(key, path)` (0.19), `hosted_path_refused()` (1.13),
  `resume_session(actor, key, answer)` (1.17): have
  the core hold an agent session of the extension's own
  ([Sessions hébergées](#sessions-hébergées-019)).
- `write_to_node(actor, NodeWrite)` (0.23): type a text into the session of a Node that waits
  for a person, on behalf of `actor`, and submit it ([Answering a Node](#answering-a-node-023)).

- `call_extension(actor, callee, name, payload)` (0.53): call another extension by name
  ([The call between extensions](#the-call-between-extensions)).

`NeutralHost` allows everything, publishes nothing, answers the core's catalogue alone, creates no
Run (`503`), names no Projet, knows no Run's Projet, signals nothing, sees nobody on a Run, knows no cost and holds no
Session hébergée (`503`), writes into no Node (`503`) and keeps no history of the Runs (`503`): the host of `ExtensionContext::new`, and
a stand-in in an extension's tests.

## The call between extensions

*Unreleased, API 0.53.* An extension that needs another **by name** asks the Host, which relays:
`host.call_extension(&actor, "callee", "name", json!({ … })).await` answers the callee's JSON, or a
`CallRefused`. The two never talk directly, and the caller does not know whether the callee is
compiled or installed.

The callee implements `Extension::on_call(&ExtensionCall) -> Result<Value, CallRefused>`:
`call.name` is what is asked, `call.payload` its JSON, `call.actor` on whose behalf, and
`call.caller` **the id of the extension that calls**, which the core names (the caller's own id
for a compiled extension, the one its channel's secret names for an installed one), never a
field the caller states. `on_call` runs on a blocking thread and may take its time; by default it
answers `unknown_call`.

A call that has no answer is refused with a typed `CallRefused { status, reason, message }`:

| Cause | Status | `reason` |
|---|---|---|
| no extension with that id (never installed, or removed meanwhile) | `404` | `extension_absent` |
| the callee does not know `name` | `404` | `unknown_call` |
| the callee panicked, its process is down or answered nonsense | `502` | `call_failed` |
| a host that relays nothing (`NeutralHost`, a daemon stopping) | `503` | `unavailable` |
| a refusal of the callee's own | its own | its own |

The call is not an Operation: the callee decides what it lets a caller do, with `call.caller` and
`call.actor` in hand. Never call it from a hook: it waits for the callee. The additive change
needs no change of an existing extension.

## Admission of a request

`identify` names the caller; when **no** extension does, the core asks every extension's
`admit(request)` (method, URI, headers) before any route runs:

| `Admission` | Answer |
| --- | --- |
| `Admit` | served, as without extension |
| `Refuse { reason }` | `401` `{"error": "unauthenticated", "message": "authentication required: <reason>", "reason"}` |
| `Redirect { to }` | the same `401`, plus `"redirect": "<to>"`: the page to sign in on |

Every `401` carries `WWW-Authenticate: Bearer`. The admission guards every route: the API, `/ws`,
the terminals' PTY (`/sessions/<id>/pty`), `/ext-cli/<id>`, `/actors/*` and every extension's
routes under `/ext/<id>/`, fallbacks included. It never guards the SPA's own files: the
interface always loads, asks `GET /actors/me`, and follows a `redirect` with `next=<path, query
and hash>` appended ([extension-ui.md](extension-ui.md#signing-in)). So an extension that refuses
anonymous callers **admits its own sign-in page by its path** (and whatever that page needs).

The CLI sends `PDO_TOKEN`, when set, as `Authorization: Bearer <token>` on every call to the
daemon (`pdo ext …`, `pdo complete`, `pdo run …`, the node sessions' hooks): `identify` reads it.

## Display names

```rust
use pdo_extension_api::{Actor, ActorDisplay};

fn display_name(&self, actor: &Actor) -> Option<ActorDisplay> {
    match actor {
        Actor::Identified { namespace, id } if namespace == "test" => {
            self.users.name_of(id).map(|name| ActorDisplay::new(name).with_avatar(format!("/ext/test/avatars/{id}")))
        }
        _ => None,
    }
}
```

`ActorDisplay` is `{ "name": "Alice", "avatar_url": "/ext/test/avatars/alice" | null }`. Where it
shows:

- `GET /actors/me`: `{ "actor": <Actor>, "display": <ActorDisplay> | null }`, the caller.
- `POST /actors/display` `{ "actors": [<Actor>…] }`: `{ "displays": [<ActorDisplay> | null…] }`,
  in order.
- `GET /audit`: each row's `actor` (the Actor of the request that made the mutation, absent on
  older rows and outside a request) and `actor_display`.
- The interface: the authors of the Review's comments, their replies, resolutions and
  reopenings (0.14); `useCurrentActor()` and `useActorDisplay(actor)` of `@pdo/extension-ui` for
  the extensions' bundles. The core draws no person on a Run (0.12): neither on its row nor in
  its Info tab; an extension does (`run/item/people`, `run/info`).

An `Actor` on the wire: `{"kind": "local_operator"}`, `{"kind": "agent", "run_id", "node_id"}`,
`{"kind": "trigger", "trigger_id"}`, `{"kind": "identified", "namespace", "id"}`.

## The catalogue of the Ressources

The core's 20 Ressources, then each extension's declarations in registration order:

```http
GET /resources
```

```json
[
  { "resource": "run", "label": "Runs", "description": "See, create, steer, archive and delete Runs",
    "verbs": ["read", "create", "delete", "edit_repos", "…"], "extension": null },
  { "resource": "test/note", "label": "Notes", "description": "The notes of a folder",
    "verbs": ["create", "update", "delete", "archive"], "extension": "test" }
]
```

Since 0.11, `node` lists `import_files` (the files a user imports into a node with a live session)
and `send_text` (a text written into its terminal input, without Enter): an extension of rights
that maps the node verbs maps these two as well, or they follow its default.

The same list comes from `Host::catalogue()` inside the daemon, and `core_resources()` /
`catalogue(manifests)` build it without a daemon. An extension of rights reads it to list what
rights can be set on, without knowing the other extensions.

`pipeline` × `validate` (0.11) sets the Projets a Pipeline is offered to, or listed first for, by the launch forms
(`PUT /pipelines/{id}/validation`, CONTEXT.md « Pipeline validé »). Targeted on the Pipeline's id,
in no Projet: a Pipeline belongs to the instance. An extension of rights that maps the Pipeline
verbs maps this one too, or the Validate button is refused.

Since 0.26, the shared configuration is read too: `pipeline`, `library_entry`, `agent_profile`,
`skill`, `skill_folder` and `instance_settings` list `read`, and the Ressource `audit` (the audit
journal of the instance) has the one verb `read`. Each read is untargeted, in no Projet (*The
reads*). An extension of rights that maps no right to these reads refuses them, and its callers see
empty views with the refusal's sentence.

## The launch of a Node (0.8)

`node_env` and `node_preamble` receive a `NodeLaunch`: `run_id`, `node_id`, `iter`, `kind`
(`agent` or `script`), `created_by` (the Actor of `run` × `create`: the caller of `POST /runs`,
or `{"kind": "trigger", …}` for a fired Run), `trigger` (`{id, editor}`: the Trigger that fired
the Run and its last editor then), `repository` (the Run's primary repository) and `project`
(the id of the Projet owning it).

- **Variables** (`node_env`): exported before the Node's command on the host, forwarded by
  name (`-e NAME`) on the `docker exec` in a sandbox. Their values never sit in the argv of a
  process (`ps` shows none): the session's script reaches `bash` through a `0600` file in the
  user's private folder (`$XDG_RUNTIME_DIR`, else the temporary folder), deleted before the
  harness starts and whatever the launch's outcome; only its path goes to `tmux`. The same holds
  for every session the core launches (a Node, its Retry and its resume, a Session hébergée, the
  Pipeline Manager, the support agent). The values do stay in the harness's environment
  (`/proc/<pid>/environ`, readable by the same user only). In a sandbox they are also in the
  environment of the host's `docker` client, so a `DOCKER_*` name steers it. A name the core sets is **never
  overwritten**: dropped with a warning (`PATH`, `HOME`, `PDO_RUN_ID`, `PDO_NODE_ID`,
  `PDO_NODE_ITER`, `PDO_ATTEMPT`, `PDO_DAEMON_URL`, `PDO_SBX_SESSION`, `PDO_SESSION_ID`,
  `PDO_RUN_PRIVATE_DIR` (below), a Node's
  `PDO_SOURCE_BRANCH` and `PDO_SECONDARY_BASE_BRANCHES`, the harness's variables, a script's
  `PDO_INPUT_*`/`PDO_OUTPUT_*`/…, the sandbox profile's env). A name that is no shell identifier
  (`[A-Za-z_][A-Za-z0-9_]*`) is refused. Other `PDO_*` names are allowed (`PDO_TOKEN`).
- **Declared variables** (CORE-382): the instance's, the Projet's, the Run's and the node's
  `env` key are exported in the same way, over the extensions' variables of the same name (a
  declared variable is the operator's most specific choice); a name the Run's sandbox profile
  sets stays the sandbox's. They are frozen on the `NodeStarted` as `declared_env`
  (`[{name, value, layer, secret}]`, a secret with a `null` value).
- **`CLAUDE_CONFIG_DIR`**: when a Node gets one, it is frozen on its `NodeStarted`
  (`claude_config_dir`), and the core reads that Node's Claude Code transcripts, for its cost
  and its liveness, under `$CLAUDE_CONFIG_DIR/projects/`.
- **Git identity** (`GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME`,
  `GIT_COMMITTER_EMAIL`): the ones a Node gets are frozen on its `NodeStarted` (`git_identity`,
  these four only: the rest of the environment may hold secrets and is never written to the
  event log). They sign every commit of the Node's delivery: `<Run> > <Node> iter-<N>: completed`, the
  commit in an isolated Node's sub-worktree, its merge into the Run's worktree and the
  resolution commit in the Node's favour. A daemon with no git identity of its own then
  delivers, provided all four are given (a missing or empty one falls back to the daemon's).
  Without them, the delivery keeps the daemon's identity.
- **The Run's private folder** (*Dossier privé du Run*, contract 1.8): each Run, a child Run
  included, has a folder of its own, outside its worktree, that only the user its sessions run as
  can read (`0700`), made before its first Node and removed with the Run. Name it in a **value**
  with the constant `RUN_PRIVATE_DIR`, the text `{run_private_dir}`, alone or inside a path:

  ```rust
  fn node_env(&self, _launch: &NodeLaunch) -> NodeEnv {
      [("TOOL_CONFIG_DIR".to_string(), format!("{RUN_PRIVATE_DIR}/tool"))].into()
  }
  ```

  The Runner that carries the Run writes the absolute path there at every launch: a Node, its Retry
  and its resume, and the Pipeline Manager (`session_env`), on the host as in a Sandbox, where the
  folder is mounted at the same path. The extension never knows that path, which means something on
  that Runner only: what goes in the folder is written by the session itself (a wrapper, a
  credential helper). The core makes the folder alone, never what a value names under it
  (`tool` above). Every session of the Run reads the folder's path in `PDO_RUN_PRIVATE_DIR` too,
  with or without an extension.
  - `CLAUDE_CONFIG_DIR` cannot name it: the core reads the transcripts under that folder. Such a
    variable is dropped with a warning.
  - On a provided Runner whose `pdo` predates it, a launch with a variable that names the folder is
    refused, with the names of the variables: the Node is interrupted, and nothing starts without
    its configuration.
  - The folder is not carried to another Runner: a Run relaunched elsewhere starts with an empty
    one there. A container created before the update of `pdo` does not see the folder until its Run
    recreates it.
- **Preamble** (`node_preamble`): placed at the very top of an agent's prompt, before
  `# PDO Runtime Preamble`, followed by a blank line. Never asked for a script.

The Run carries who created it on the API: `created_by` on `GET /runs/<id>` and `GET /runs`,
`trigger_editor` on a fired Run (`GET /runs/<id>`); a Trigger carries `last_editor`, set at its
creation and at each `PATCH`. All three are the Actor's JSON, absent when unknown.

## The launch of every session (0.13)

A Node is not the only session that makes an agent act: the Pipeline Manager of a Run, the
support agent and a Session hébergée of kind agent do too. `session_env` and `session_preamble` receive a `SessionLaunch` for each:

```json
{ "session": { "id": "pdo-mgr-<run>", "kind": "manager", "run_id": "<run>",
               "node_id": null, "iter": null },
  "started_by": { "kind": "identified", "namespace": "acme", "id": "bob" },
  "projects": ["p1"],
  "node": null,
  "working_dir": null }
```

- `session.kind`: `node`, `manager`, `library_assistant` (no longer started since the library
  assistant was removed, CORE-536; kept so an extension that names it still builds), `hosted` (0.19, a Session hébergée:
  `session.extension` and `session.key` name it, absent for the other kinds), `support_agent`
  (0.30, the Agent de support), or `shell`, in the
  events only: a run shell runs no agent and asks no hook. `session.id` is the tmux session's name, the one the
  terminals use (`/sessions/<id>/pty`), but for the support agent: there it is the name of its
  person's agent (`pdo-support-…`), the same for each one they open, and the target of its
  Operations. Its terminal is that of its Run.
- `started_by`: who starts the session. A Node: the creator of its Run. The Pipeline Manager:
  the creator of the Run when it starts with the Run (`manager_enabled`), otherwise the Actor
  whose gesture starts it (its Start, `POST /runs/<id>/manager/start`; the sending of review
  comments, `POST /runs/<id>/review/comments/send`, which starts it on demand). The support
  agent: the Actor who opens it. `null` for a Run created before the core recorded its
  creator.
- `projects`: the Projet recorded on the Run (ADR-0087), or the Projet of a Session hébergée;
  none for a Run in no Projet and for the support agent.
- `node`: for a Node, its `NodeLaunch` (above); `null` otherwise.
- `working_dir` (0.34): the absolute path of the folder a session no Pipeline holds runs in, the
  folder its tmux session starts in, on the machine of the Runner it is on. The Agent de support:
  the empty folder of its Run, with its instructions and its skills. A
  Session hébergée: the folder it is opened in, resolved again at each relaunch (a relaunch
  publishes the folder of that launch). `null` for a Node (read `node.repository`) and for the
  Pipeline Manager. An extension that sets a `CLAUDE_CONFIG_DIR` reads it to trust that folder
  ahead of time, so the harness does not stop on its trust dialog.

By default `session_env` answers `node_env(launch.node)` for a Node and nothing for any other
session, and `session_preamble` the same with `node_preamble`: an extension that only knows the
0.8 hooks behaves as before. The rules of `node_env` hold for every session (a core variable is
never overwritten, the first registered extension wins a name, a panic adds nothing). The
manager's preamble goes before its runtime preamble.

The library assistant and its routes (`/sessions/libassist*`, the Operation `pipeline` ×
`open_assistant`) are gone (CORE-536): the Pipeline assistant button opens the support agent,
which edits the shared draft with `pdo pipeline draft`, through `GET | PUT
/pipelines/{id}/draft/content` (`pipeline` × `read`, `update`).

## Session events (0.13)

The core publishes three events about its sessions, `SessionEvent` in the crate:

```json
{ "type": "session_started" | "session_taken_over" | "session_ended",
  "actor": { "kind": "identified", "namespace": "acme", "id": "bob" } | null,
  "session": { "id": "pdo-<run>-worker-iter-1", "kind": "node", "run_id": "<run>",
               "node_id": "worker", "iter": 1 } }
```

- `session_started`: a session came up (a Node, a resumed Node, the Pipeline Manager, the
  support agent, a run shell). `actor` is who started it, as in `SessionLaunch`.
- `session_taken_over`: an Actor took control of the session's terminal. Either it attached
  and drives the terminal (the first poste on it), or, a spectator, it took the hand from the
  pilot (ADR-0075). A spectator who only watches publishes nothing, nor does a take-over that is
  refused or changes nothing (the pilot's own). `actor` is who took control.
- `session_ended`: the session is gone, however it ended (its work is done, it was stopped,
  reaped, its harness exited). Observed within a few seconds of the end. `actor` is who started
  it; `null` for a session a previous daemon started (a Session hébergée keeps its starter across
  a restart). Revoke there what `session_env` handed over.

A session of a Run goes to every extension's `on_event` and on `/ws`, to the connections whose
Actor may read the Run; a Session hébergée and the Agent de support (`run_id` is `null`), only to
the extensions.
Without an extension, nothing is published. `SessionEvent::from_event` reads one back in
`on_event`; it answers `None` for a `kind` of session added by a later version of the API, so
read the JSON yourself if you must see every session.

## Sessions hébergées (0.19)

A Session hébergée (ADR-0092 of the core) is an agent an extension has the core hold, without a
Pipeline of a person. The extension names it by a key of its own; the core records it, keeps it
across a restart of the daemon and publishes every change of its state. Since contract 1.13, a
**Run de session** executes it: a Run of one interactive agent, which never completes. It takes a
place like any Run, waits for one when there is none, and goes to the Runner the provider names;
the gestures below stay its only ones, with [its Mise de côté](#a-session-set-aside-117). In a folder of the daemon's machine, the core **writes
nothing**: no skill, no file, no hook, no branch, no worktree.

```rust
let session = host
    .open_session(&actor, OpenSession::agent("note-12")
        .in_project("p1")
        .in_folder(HostedFolder::ProjectRepo)
        .with_config(HostedConfig::default().with_model("opus").with_prompt("Read the notes")))
    .await?;
```

- **`OpenSession`**: `key` (unique among the extension's sessions), `kind` (`agent`; `shell` is
  refused since 1.13, `400`: a session has an agent work),
  `config` (`harness`, `model`, `effort`, `prompt`; naming neither harness, model nor effort
  leaves the agent to the chain any Run resolves, naming one keeps the others at the harness's
  own defaults), `folder` ([where it works](#where-a-session-works-113)), `project` (its
  Projet, or none), `pilot_guard` (its [Garde de pilotage](#a-garde-de-pilotage), an Operation,
  or none: `OpenSession::guarded_by`), `title` and `origin` (1.16, next).
- **How people find it (1.16).** The Runs list leaves the sessions out until its filter « Sessions »
  shows them, and the Stats give their cost apart, by what opened them. The core names no
  extension: it shows what `OpenSession` declares. `titled("Sketch to spec")` is the name of the
  session on its row and its page (its `key` without one). `opened_from(origin)` says what opened
  it, with a `SessionOrigin`: its `kind` (« Board », the same word for all of them, by which the
  Stats add up), its `name` (« Sprint »; none when there is only one) and its `link`, a deep link
  of the interface (`#/ext/…`, `#/runs/…`) the page offers as « Open the Board ». Without an
  origin, it reads as the extension's id. The three are frozen at the opening, and shown to
  whoever may read the session. A blank text, one over 80 characters or a link that is not a deep
  link is refused, `400`.
- **Opening** asks the Operation `session` × `open` (untargeted, in its Projet), resolves the
  folder (`400` when it is relative, missing, or a `project_repo` without a Projet or a
  repository) and the harness (`400` for one the core does not know), then creates its Run, which
  is assigned like any other: a provider that refuses it is `409` with its reason
  (`AssignmentRequest::session` tells it what it is asked for). It takes a place, on its Runner and
  under the **Cap de sessions concurrentes** of the daemon's machine; with none free it is opened
  all the same (`201`), stays `starting`, and its `waiting` says why (`reason`, and the provider's
  `remedy` and `link`) until it starts by itself. Before 1.13, a full Cap refused it (`409`). A key
  the extension already gave is `409`, an ended session's included: its record keeps the key. A
  refused Operation is `403`; nothing refused leaves a session nor a Run.
- **Its launch**: the Contribution au lancement of every extension is asked with the Actor of the
  gesture as `started_by` (`session_env` and `session_preamble`, `session.kind` `hosted`). The
  agent reads the extensions' text then its `prompt`, and
  **nothing of the core** (no runtime preamble, no completion). Its environment holds `PDO_SESSION_ID`
  (its id), `PDO_DAEMON_URL` and `PDO_LIVE_DIR` (its Artefacts live, below), never `PDO_RUN_ID`
  nor `PDO_NODE_ID`, then the extensions' variables (an extension never sets one of the core's).
  No skill is delivered. What the agent reads first, its settings and its Artefacts live are in
  the tree of its Run, never in a folder of the machine it works in.
- **`HostedSession`**: `id` (its tmux session's name, an opaque text: what its terminal is
  opened by, `/sessions/<id>/pty`, with the same Poste, Pilote and Prise de main as any session),
  `extension`, `key`, `kind`, `config`, `folder` (as asked for), `cwd` (the folder it works in, as
  the daemon mirrors it for a Runner of its own), `project`,
  `started_by`, `state` (`starting`, `running`, `awaiting_user`, `ended`), `end_reason`
  (`terminated` or `exited`), `wait_message` (while `awaiting_user`, what its agent said it
  waits for; absent otherwise, and when it only ended its turn), `waiting` (1.13: why it is not
  started yet, or since 1.17 not resumed yet, while it waits for a place; absent otherwise),
  `set_aside` (1.17: [set aside](#a-session-set-aside-117), and how far its resume went; absent
  otherwise), `question_hooks` (1.13: whether a question its agent asks in its
  harness's own dialog declares its wait by itself, below), `run_id` (1.13: the Run that executes
  it), `terminal_zoom` (its Zoom du terminal, in percent, 100 for a new
  session), `pilot_guard` (its Garde de pilotage, absent without one), `created_at`, `updated_at`.
- **Reading** (`hosted_session(key)`, `hosted_sessions()`) is synchronous and answers only the
  calling extension's sessions, ended ones included.
- **Terminating** asks its [Garde de pilotage](#a-garde-de-pilotage), when it has one, then
  `session` × `terminate` on the session (its id, in its Projet), ends it
  (`terminated`), then kills its process. Its record stays. An ended session is answered as it
  is, with the reason it ended for; `404` for a key never given. Terminated while it is still
  being launched, the session never runs: `open_session` answers it ended.
- **Relaunching** an ended session asks `session` × `relaunch` on it, resolves its harness again
  and takes a place, or waits for one (`starting`, its `waiting` saying why). It works where it
  did: on the Runner it is on, on another when that one was lost (its conversation follows it,
  the files it left in its folder do not). One opened in a folder of the machine is `409`, with
  the reason, once no session may open there. The Actor of the gesture
  now starts it: the Contribution au lancement is asked anew for them. An agent **resumes its
  conversation** when its harness re-enters one by the identity pinned at its launch (`claude`,
  `copilot`, `pi`), its harness did not change and the conversation was written (an agent nobody
  ever spoke to starts anew): it reads nothing again, and its model and
  effort, as now configured, are re-posed. It is `awaiting_user` at once (1.17): its last turn is
  over. Otherwise (a harness that pins no identity, another
  harness) it starts a new conversation and reads the extensions' text and its `prompt` again;
  never a blind continue. Same `id`, same terminal. `409` for a session
  that is not `ended`. One a core before the contract 1.13 opened was stopped by the update (see
  [the runbook](runbook.md#sessions-an-earlier-version-left-open)): it keeps its key, its Projet, its
  configuration, its zoom and who started it, and its relaunch opens its Run, with a new `id` and a new
  conversation: find it again by its key (the shared module's bricks
  [follow it](extension-ui.md#the-detail-of-a-session-hébergée) by themselves). When that Run does not
  start, `hosted_session_changed` gives the session again as it was.
- **Configuring** an agent session (`configure_session`, a whole `HostedConfig`) asks `session`
  × `configure` on it; the configuration replaces the whole previous one, is recorded and
  published at once, and applies at its next relaunch: a running agent keeps the one it was
  launched with, and a resumed conversation does not read a new initial prompt. `400` for a
  harness the core does not know.
- **Its Zoom du terminal** (`zoom_session`, in percent from `MIN_TERMINAL_ZOOM` 50 to
  `MAX_TERMINAL_ZOOM` 200) asks `session` × `zoom` on it, then is recorded and published at once:
  the size of its terminal's text on every Poste, wherever it shows, live or ended. `400` out of range, after the Operation. Any Poste sets it too, through
  `PUT /sessions/<id>/terminal-zoom` (the same Operation, for the browser's Actor); the
  terminal `@pdo/extension-ui` exports follows it (see extension-ui.md).
- **Laying a text** (`type_in_session`) asks `session` × `type` on it, then pastes the text in
  its input as one bracketed paste, **without** Enter: it waits there for a person to complete
  and submit it, as a file dropped on a terminal. `400` for an empty text, `409` for a session
  that is not running (or a paste tmux refused). The Enter that submits it lifts a declared
  wait.
- **Forgetting** an ended session asks `session` × `forget` on it, then erases its Run, with
  the folder and the branch it had of its own (its Artefacts live included) and publishes `hosted_session_forgotten`
  (`HostedSessionForgotten`, the session as last recorded). Its key is free again. `409` for a
  session that is not `ended`.
- **Its life**: a session whose process exits ends (`exited`) within a few seconds. A restarted
  daemon takes back the live ones with who started them (an `awaiting_user` one still waits),
  and ends (`exited`) those whose process is gone. The live sessions of an extension the
  restarted daemon does not have are terminated (`terminated`), their record kept. One whose
  Runner is lost ends (`exited`), and comes back by itself if that Runner does. Attaching
  its terminal is `session` × `attach` in the Projet of its record; with `session` × `read`
  alone, the terminal opens read-only (see *A terminal watched read-only*).
- **Its declared wait**: `pdo wait-user [--message]` typed by its agent (it reads
  `PDO_SESSION_ID` when there is no `PDO_RUN_ID`) asks `session` × `wait_user` on it for the
  caller (the Actor its token names) and makes it `awaiting_user`, with its `wait_message`; a
  repeat with the same message is a no-op. An Enter typed in its terminal after at least one
  typed character (a laid text counts) asks `session` × `resume` for the typist and makes it
  `running` again. `pdo wait-user` in a session that is not running exits `3`
  (`hosted_session_not_running`). The core tells the agent none of it: the extension's text
  does, if it wants the agent to wait.
- **Its finished turn** (1.17): an agent whose turn is over and whom nobody answers waits for a
  person, whether it says so or not. The harness's hook of the turn's end (`POST
  /sessions/<id>/wait-user/turn-ended`: `session` × `wait_user`, for the caller) makes it
  `awaiting_user`, without a `wait_message`; one that waits already, or is not running, is left
  alone. The next text submitted in its terminal makes it `running` again, as above. An agent at
  work never waits: with a command it left running in the background, it stays `running`, until a
  turn ends with that work over. A harness without that hook, or a session in a folder of the daemon's machine
  opened without the hooks, declares its wait only with `pdo wait-user`.
- **A question in its harness's own dialog** (1.13): with `question_hooks`, the session is opened
  and relaunched with the harness's hooks of a Node. The question makes it `awaiting_user`, its
  text in `wait_message`; the choice made in the dialog, by its arrow keys too, makes it `running`
  again (`POST /sessions/<id>/wait-user/lift`, called by the hook: `session` × `wait_user`, for
  the caller; a session that does not wait is left alone). Escape answers nothing: it still waits.
  Without `question_hooks` (a harness that has no such hook), only `pdo wait-user` declares.
- **Never completed**: `pdo complete`, `pdo fail` and `pdo skip` in a Session hébergée exit `3`
  with `REFUSED — hosted_session` and change nothing: it ends when someone terminates it. The
  gestures of a Run (stop, pause, archive, complete, retry) are refused on the Run that executes
  it, all but its Mise de côté and the resume that follows; reading that Run asks `session` ×
  `read`.
- **Its Artefacts live**: the files its agent writes in `PDO_LIVE_DIR`, a folder of its Run,
  never in a folder of the machine it works in, kept from one relaunch to the next and erased when it is
  forgotten. `live_artifacts(key)` lists them (`LiveArtifact`: `path` under the folder,
  `/`-separated, `size`, `modified_at`; `404` for a key the extension never gave, `503` from a
  host that holds no Session hébergée), `live_artifact(key, path)` reads one (`404` for a file
  that is not there, `400` for a path that leaves the folder; a link that leads out of it is
  not read). Each change of the list (a file added, written or removed) is published within a
  few seconds as `hosted_live_artifacts_changed` (`HostedLiveArtifactsChanged`), with every
  Artefact live the session now has.

### Where a session works (1.13)

`OpenSession::folder` is a **folder of the daemon's machine**, used as it is, or **a folder of its
own**, on the Runner that carries it:

| `folder` | Works in | Where a folder of the machine is not given |
| --- | --- | --- |
| `{"kind": "path", "path": "/abs"}` | that folder | `409`, with the reason |
| `{"kind": "project_repo"}` | the primary repository of its Projet | a copy of it, at its default branch |
| `{"kind": "home"}` | the home folder of the daemon's user | an empty folder |
| `{"kind": "repository_copy", "repository"?, "branch"?}` | a copy of that repository of its Projet (its primary one without `repository`), on a branch of its own started from `branch` (its default one without) | the same |
| `{"kind": "empty"}` | an empty folder, without repository | the same |
| none named (`HostedFolder::Unset`) | `project_repo` in a Projet that has a repository, else `home` | the same |

A folder of the daemon's machine is not given to a session while an extension imposes a Sandbox
(`Host::impose_sandbox`), nor while the embedded Runner takes no Run. `Host::hosted_path_refused()`
answers why now, `None` when one may be chosen: ask it before offering the choice. The other
kinds always open, so an extension that names none of them, or `project_repo`, needs no change.
A session opened in such a folder runs on the daemon's machine, without a Sandbox.

### A session set aside (1.17)

A session that waits for a person holds its place on a Runner for nothing. As a Run
([A Run set aside](#a-run-set-aside-adr-0133)), it gives that place back and resumes later where it
was, on the Runner it left when it has a place, else on another. The core never does it by itself.

- **Setting it aside** is `Host::set_aside_run` with the session's `run_id` (a provider of Runners
  does it for the core, without an Actor), `POST /runs/{run_id}/set-aside` or `pdo run set-aside
  <run_id>` for a person: its Garde de pilotage, when it has one, then `session` × `set_aside` on
  the session, in its Projet. The refusals are those of a Run, the same codes: `node_working` or
  `turn_not_ended` for an agent at work, `node_cannot_resume` for a harness that does not resume a
  session by its identity, with the reason, `embedded_runner` on the daemon's own Runner. Refused,
  it keeps its place and nothing changed.
- **What you read**: `state` stays `awaiting_user`, and `HostedSession::set_aside`
  (`HostedSetAside`) is there as long as it lasts, in every read and in each
  `hosted_session_changed`; the journal gains `set_aside`, then `resumed` once it is back.

  | Field | Says |
  | --- | --- |
  | `since` | when it was set aside |
  | `phase` | `set_aside`: nobody asked for its resume, or it was refused; `waiting`: asked, no Runner has a place, and the session's `waiting` says why; `resuming`: a Runner took it |
  | `runner_name` | the Runner it left |
  | `resuming_on` | the Runner it resumes on, while `resuming` |
  | `answered` | `true` when an answer is kept for its agent; its text is not told |
  | `refusal` | why its last resume was refused |

- **Resuming it**: `resume_session(actor, key, answer)` asks its Garde de pilotage, then `session` ×
  `resume`, then asks for its Affectation (`AssignmentRequest::previous_runner` is the Runner it
  left, `session` is `true`). It answers the session as it then stands, `phase` `resuming` or
  `waiting`: the rest comes by `hosted_session_changed`. With an `answer`, the agent reads it first;
  without one (« Resume »), it only learns that it changed machine, and waits for a person again. An
  answer typed while it waits for a place is kept until a Runner has one. `409` when it is not set
  aside, or when the provider refuses it, with the reason; `400` for an answer over 16 KiB. The
  same resume is asked by `POST /runs/{run_id}/commands {"kind": "resume_run"}`, `pdo run resume
  <run_id>`, and by an answer to its Run (`POST /runs/{run_id}/nodes/__session__/reply`), which
  asks `session` × `type` instead.
- **What comes back**: its conversation, its Artefacts live, and the uncommitted work of a copy of a
  repository. A session without a repository finds its files on the Runner it left; on another one
  its folder is empty: its agent is told so when it resumes, and told at its launch to keep what
  matters in its Artefacts live.
- **Meanwhile**, `type_in_session` is `409` (it has no terminal to type in) and `relaunch_session`
  too (it is not ended). It may be configured, terminated, then relaunched as any session: its
  uncommitted work is kept until then, and comes back as above. Its archive deletes that work: it is
  refused (`409 work_not_retained`, reason `set_aside`, each file and unpushed commit named) unless
  it is forced. `forget_session` forces it.

```json
"state": "awaiting_user",
"waiting": { "reason": "Every Runner is full." },
"set_aside": { "since": "2026-12-31T10:15:00Z", "phase": "waiting", "runner_name": "one",
               "answered": true }
```

### A Garde de pilotage

A Session hébergée runs with the Droits of whom started it (its token). Who drives its terminal
acts with those Droits; `session` × `attach` alone does not say who may. An extension that keeps
that to some people names, when it opens the session, an Operation of its own: its **Garde de
pilotage** (`OpenSession::guarded_by`, `pilot_guard` on the wire). The core records it with the
session (it survives a restart) and asks it, **as it is written** (resource, verb, target,
Projets: the core never rewrites them), **before its own Operation**, for every gesture that
drives the terminal:

```rust
let guard = Operation::new(ResourceKind::Extension { extension: "acme".into(), kind: "note".into() },
                           Verb::Action("pilot".into()))
    .on("note-12")
    .in_projects(["p1"]);
host.open_session(&actor, OpenSession::agent("note-12").in_project("p1").guarded_by(guard)).await?;
```

On the wire, the guard is the Operation as it serializes, its `resource` the wire name of its
`ResourceKind` (a string, `<extension>/<kind>` for an extension's):

```json
"pilot_guard": { "resource": "acme/note", "verb": { "action": "pilot" }, "target": "note-12",
                 "projects": ["p1"] }
```

- **Its terminal** (`WS /sessions/<id>/pty`): guard, then `session` × `attach`. A refused guard
  is a `403` with the guard's Phrase de refus (a `404` when the refusal is concealed), and **no
  read-only fallback**: nothing of the terminal's output. Allowed, the rest is as before
  (`attach` refused, `read` allowed: read-only).
- **Its Prise de main** (`take_control`): guard, then `session` × `take_control`.
- **Its window** (`POST /sessions/<id>/attach`): guard, then `session` × `attach`. A refused
  guard is a `403` with its Phrase de refus (a `404` when the refusal is concealed). Allowed, a
  session absent from the daemon's tmux is a `404` too, worded alike (« no terminal session »),
  as the access route answers both.
- **Laying a text** (`type_in_session`), **configuring** and **relaunching** it, through the
  Host or by its id: guard, then `session` × `type`, `configure` or `relaunch`; refused, nothing
  pasted, changed or relaunched: `403` through the Host, `403` by its id (`404` when the refusal
  is concealed).
- **Setting it aside** and **resuming** it (1.17), through the Host or by its Run: guard, then
  `session` × `set_aside` or `resume`. **Answering** it by its Run, or writing in its terminal by
  its Run: guard, then `session` × `type`. A provider of Runners that sets it aside has no Actor:
  the guard is not asked.
- **Terminating** it, through the Host or by its id (`POST /sessions/<id>/terminate`): guard,
  then `session` × `terminate`. Stopping it ends what its starter runs there; refused, it goes
  on: `403` through the Host, `403` by its id (`404` when the refusal is concealed). Forgetting
  an ended session and its zoom do not ask the guard.

The guard is asked before the core's Operations, so its refusal is what a person reads, even one
`session` × `read` would hide the session from: an extension that conceals a session from
someone conceals its guard's refusal to them too. A concealed refusal of the guard answers every
gesture it guards by the session's id (its terminal, its access route, its window, configuring,
relaunching, terminating) as for a session nobody has: `404`, no sentence. It conceals only what the guard
guards: the reads answer `session` × `read`, so an extension that hides the whole session from
someone conceals that read too. The core does not check that whoever opens the
session holds its guard, and the guard stays the same for the session's whole life, relaunches
included. It travels with the session (`HostedSession::pilot_guard`): whom `session` × `read`
allows and every extension's `on_event` read it.

Terminating, forgetting, zooming it and its reads (`hosted_session`, `GET /sessions/<id>/hosted`,
its journal, its Artefacts live, `hosted_session_changed` on `/ws`) do not ask it: they show
nothing of its terminal. The guard hides the terminal, not the session: whom `session` × `read`
allows still reads its record (its `config` with the initial prompt, its `wait_message`, its
Artefacts live, who drives it). A session without a guard is driven as before. Rights are read
when a connection opens: a terminal already open keeps its access until it reconnects.

Each change of its state is published as `hosted_session_changed`, to every extension's
`on_event` and, on `/ws`, to the connections whose Actor may run `session` × `read` on it (in its
Projet); `HostedSessionChanged::from_event` reads it back. The Operations on a session reach
`/ws` the same way: an `operation_applied` on the Ressource `session` only reaches the connections
that may read that session (an opening, untargeted, those that may read the sessions of its
Projet). The whole session travels, its
`config` (the initial prompt included) and its `cwd` too: every extension receives it.

```json
{ "type": "hosted_session_changed",
  "session": { "id": "pdo-20261231-101500-1a2b3c4-__session__-iter-1",
               "run_id": "20261231-101500-1a2b3c4", "extension": "acme", "key": "note-12",
               "kind": "agent", "config": { "model": "opus" },
               "folder": { "kind": "project_repo" }, "cwd": "/repos/app", "project": "p1",
               "started_by": { "kind": "identified", "namespace": "acme", "id": "bob" },
               "state": "running", "end_reason": null, "terminal_zoom": 100,
               "created_at": "…", "updated_at": "…" } }
```

Its Artefacts live and its forgetting are published the same way, to the same connections:

```json
{ "type": "hosted_live_artifacts_changed", "id": "pdo-20261231-101500-1a2b3c4-__session__-iter-1",
  "extension": "acme", "key": "note-12",
  "artifacts": [{ "path": "plan.md", "size": 812, "modified_at": "…" }] }
{ "type": "hosted_session_forgotten", "session": { "id": "pdo-20261231-101500-1a2b3c4-__session__-iter-1", … } }
```

Its start (and each relaunch), the take-overs of its terminal and its end are also
`session_started`, `session_taken_over` and `session_ended` ([Session
events](#session-events-013)), to the extensions only.

**Its detail.** The core also keeps the journal of each Session hébergée, its last 50 changes
(opened, running, waiting with its question, set aside, answered, terminated, exited, relaunched,
configured; who made each gesture), recorded with it. The detail of a session the extension's UI
composes from the core's bricks reads and drives it by its id, from any Poste, with the gestures
above as the browser's Actor: `GET /sessions/<id>/hosted`, `POST …/terminate`, `POST
…/relaunch`, `PUT …/config`, `GET …/events`, `GET …/live[/<path>]`
([extension-ui.md](extension-ui.md#the-detail-of-a-session-hébergée)). Other extensions add tabs to
that detail at `session/detail`; a page of `topbar/end` may show a counter on its icon
(`UiContribution::with_counter`, answering a `PageCounter` for the Actor of the request); since
0.20 so may a panel or an action of `topbar/end`, and a global Action of `palette` shows the same
counter on its row.

## Answering a Node (0.23)

An extension answers a Node that waits for a person from elsewhere than its terminal (a message,
a notification): `host.write_to_node(&actor, NodeWrite::new(run_id, node_id, text))` types the
text into the Node's session as `actor` would type it, then presses Enter. `.at_iter(n)` aims at
one iteration; without it, the Node's current one.

- **The right.** The Operation `session` × `take_control` is asked first, on the Node's session
  (`pdo-<run>-<node>-iter-<n>`), in the Projets of its Run: `actor` writes only where it could take
  the hand. Refused: `403`, reason `refused`, the refusal's reason as message.
- **The wait.** The Node must wait for a person at that iteration: a declared wait (`pdo
  wait-user`) or a completion not released, in a live Run, its session still up. Running, ended,
  waiting on its children, at another iteration: `409`; a Run or a Node the core does not know:
  `404`. Both with the stable reason `not_waiting` (`NODE_NOT_WAITING`) and the message « the node
  no longer waits » (`NODE_NOT_WAITING_MESSAGE`). Nothing is written.
- **The text.** Blank, or over 16 KB (`NODE_WRITE_MAX_BYTES`): `400`, reason `invalid_text`. A text
  on several lines is pasted on one line (a line break would submit early), then submitted once.
  What the Node's input already holds (a draft someone left in the terminal) stays in front of
  the text and is submitted with it. A paste or an Enter tmux refuses: `502`, reason
  `write_failed`.
- **What follows.** The Node resumes (`running`); its resumption names `actor` (`NodeResumed`,
  `{"source": "extension", "actor"}`). `actor` is announced as taking control of the session
  (`session_taken_over` with `actor`, [Session events](#session-events-013)), as a person who
  takes the hand is: an extension that counts who acted on a Run counts it the same way.
- **One at a time.** Of two writes to the same wait, the second finds the Node running and is
  refused `not_waiting`.

It answers `NodeWritten { run_id, node_id, iter, session }`, or `NodeNotWritten { status, reason,
message }`; `NodeNotWritten::is_not_waiting()` tells the Node that no longer waits from the other
refusals. Await it from a route or a task, not from a hook. A host that writes into no Node (the
`NeutralHost`, a daemon starting) answers `503`, reason `unavailable`.

The deep link toward a Node leads a person to it: `node_link(run_id, node_id, iter)` writes
`#/runs/<run>/nodes/<node>`, or `…/iter/<n>` for one iteration, each segment percent-encoded;
`run_link(run_id)` writes `#/runs/<run>`. Prefixed with the instance's public address, it opens the
Run with that Node selected at that iteration and its detail shown, its terminal included; a Node
the Run does not hold opens the Run alone ([extension-ui.md](extension-ui.md#toward-a-run)). The
interface writes the same links with `nodeLink` and `runLink` of `@pdo/extension-ui`.

## The creation of a Run (0.9)

A request that creates a Run may carry a value per extension: `POST /runs` (JSON, or a multipart
`extensions` field holding the JSON) takes `"extensions": {"<id>": <any JSON>}`. The core never
interprets a value; in order, before any effect:

1. an `<id>` no installed extension has is refused like an unknown field: `400`
   `{"error": "unknown extension `<id>` in `extensions`; installed extensions: …"}`;
2. the Autorisation d'opération (`run` × `create`) is asked;
3. each extension whose id is present checks its value: `validate_create(actor, ResourceKind::Run,
   value)`. A refusal answers `400` `{"error": "extension `<id>` refused the creation: <reason>",
   "extension", "reason"}`; no Run, no event.

Then the Run is created: the data is frozen in `RunStarted` (`"extensions"`, only when
non-empty), and each extension receives its value in `on_create_with_data(actor, entity, data)`
**before the Run's first Node is launched** (its `node_env` comes after), whatever the path: a
gesture, a Trigger's fire (no data), a `retry_all` (the twin carries the original's data, not
checked again). An extension that only overrides `on_create` keeps working: the default of
`on_create_with_data` calls it.

**The call may come twice for the same Run**, with the same actor and the same value. A daemon that
stopped before the Run's first Node started finishes the creation at its next start: it calls the
extensions again, since nothing says whether the first call was made, asks the Affectation again
if none was recorded (`RunnerProvider::assign`), then launches the first Node. Key what the call
records by the Run's id, so that the second one changes nothing. An installed extension is called
once its process is back; the Run waits up to a minute for it.

The surfaces that fill `extensions`:

- `pdo run create … --ext <id>.<key>=<value>` (repeatable): `extensions.<id>.<key>` = the string
  `<value>` (split at the first `=`; the same key twice is refused);
- the New Run form: a `run/new` section that `provide`s a value
  ([extension-ui.md](extension-ui.md#sections)); since 0.22 the extension's UI may open that form
  prefilled, its section starting from the data it passed
  ([extension-ui.md](extension-ui.md#opening-new-run-prefilled));
- `Host::create_run(actor, run)`: `NewRun::new(pipeline, input).in_repo(RunRepo::new(path))
  .in_project(project_id).named(name).with_extension(id, value)`; the first repository is the
  primary (its `from_branch` is the source branch), the others are secondaries. `in_project`
  (0.16) launches the Run in a Projet holding its primary repository (ADR-0087); without it the
  Run is in no Projet. The Run is created as `POST
  /runs` creates it for `actor`: the same authorization (a refused Actor gets `403`
  `operation_refused`), the same checks, the same stamps, `created_by` = `actor`, a root Run. Await
  it from a route or a task; never from a hook of the creation it starts.

### The Provenance of a Run an extension creates

`NewRun::from_source(Provenance::new(label, link))` says where the Run comes from, as a person
reads it: a short `label` ("Nightly sync") and a `link`, a deep link of the interface
([extension-ui.md](extension-ui.md#deep-links): `#/ext/<id>/<location>/<path>` or
`#/runs/<id>`) toward what started it.

- The core freezes it in `RunStarted` as `provenance` = `{ label, link, extension }`, `extension`
  being the id of the extension that created the Run, and serves it on the Run (`GET /runs/{id}`,
  `/ws`) and on its entry of `GET /runs`. A `retry_all` keeps it.
- The interface shows it as an **External source**: a chip with the label after the Run's name in
  the Runs list (a click follows the link), a value of the list's « Launched by » filter, beside
  « By hand » and the Triggers (such a Run is no longer « By hand »), and a row of its Info tab
  (the label, linking, then the extension's id).
- It is not a Trigger's `triggered_by`: the Triggers tab never sees it, and the Trigger mark of the
  row does not change.
- Only an extension sets it: `POST /runs` takes no `provenance` (`400`, unknown field), and it is
  not part of `NewRun::to_request_body`. The creation is refused with a `400`, before anything
  exists, for a blank label, a label longer than `Provenance::MAX_LABEL` (80) characters or holding
  a control character, and a link that is not a deep link the interface follows (`#/ext/…`,
  `#/runs/…`) or holds a space.

## Presences (0.12)

The core knows which Actors have a Run open in a browser. Each tab of the interface says on its
event stream which Run it shows (`{"type": "show_run", "run_id": "<id>" | null}` on `/ws`,
again at each reopening); a Run its Actor may not read, or that does not exist, counts as none.
An Actor is **present** on a Run while one of its tabs at least shows it: it arrives with its first
tab, and leaves when its last one shows another Run, none, or closes (its connection ends).

- `Host::presences(run_id)`: the Run's Presences now, `[{ "actor": <Actor>, "since": "<RFC
  3339>" }]`, by order of arrival.
- `GET /runs/presences`: `{"runs": [{"run_id", "presences": […]}]}`, every Run someone has open
  that the caller may read.
- The events, on `/ws` (to the connections that may read the Run) and in `on_event`:

  ```json
  { "type": "presence_arrived", "run_id": "20261009-101500-a1b2c3d",
    "actor": { "kind": "identified", "namespace": "test", "id": "bob" },
    "presences": [ { "actor": { "kind": "identified", "namespace": "test", "id": "alice" },
                     "since": "2026-10-09T10:15:02.120Z" },
                   { "actor": { "kind": "identified", "namespace": "test", "id": "bob" },
                     "since": "2026-10-09T10:16:40.031Z" } ] }
  ```

  `presence_left` has the same shape; `presences` is the Run's Presences once the change
  happened. The front hands them to `run/item/people` ([extension-ui.md](extension-ui.md#runitempeople)).

The life of a connection (0.23): a Presence falls within seconds whatever happens to its
connection, a half-open one behind a proxy or a tunnel included.

- Each tab names itself when it opens `/ws` (`/ws?tab=<id>`, 1 to 64 characters among
  `[A-Za-z0-9_-]`, anything else counts as no name). A new connection of an Actor's tab
  **replaces** the connection that tab still has open: the old one is closed with the code `4000`
  and its Presence falls at once (`presence_left`), before the new one shows its Run. A tab of
  another Actor is never replaced; two tabs of one Actor (two names) keep a Presence each. The
  interface draws the name once per page load.
- The daemon sends a WebSocket Ping on `/ws` every 2 s. A connection it heard nothing from (no
  Pong, no message) for over 10 s is dropped, as is one whose writes stay stuck that long; its
  Presence falls. A browser answers the Pings by itself.

Without extension every tab is the local operator's: one Presence at most per Run.

## The history of the Runs

Three reads of the `Host` give an extension the history of the Runs, the whole of it, from
before the extension was installed: they are derived at each read from the event log and the
transcripts, nothing is stored nor kept in memory (ADR-0029). Each asks `run` × `read` for the
Actor it names, in the Projet recorded at the Run's launch, as the list of the Runs does: pass the
Actor of the request. They read the disk and the database: await them from a route or a task
(from `run_cli`, drive them with `tokio::runtime::Handle::current().block_on`). A refusal is a
`HistoryUnread { status, message }`: `400` for a period that is none (a bound that is no RFC 3339
instant, or `from` after `to`), `404` for a Run the core does not know **or** the Actor may
not read (the same answer), `500` for a log that could not be read, `503` for a host that keeps no
history (the `NeutralHost`, a daemon that starts or stops).

- `runs(actor, RunPeriod::new(from, to))`: the Runs whose `RunStarted` falls in `[from, to)` (two
  RFC 3339 instants, the window of Stats; `from` = `to` is an empty period, a malformed or
  inverted one is refused with `400`), oldest first, the readable ones only. Child Runs are
  listed, each for its own Pipeline; archived ones too. One `HistoricRun` each:

  ```json
  { "run_id": "20261130-100000-a1b2c3d", "started_at": "2026-11-30T10:00:00Z",
    "pipeline_id": "deploy", "pipeline_name": "Deploy", "launched_pipeline_id": "deploy-old",
    "pipeline_version": 3, "status": "completed", "archived": false,
    "parent_run_id": null, "project_id": "prj-1" }
  ```

  `pipeline_id` is the Pipeline the Run counts under, **absorptions applied** as in Stats
  (ADR-0077): after a rename or a Combine, the Runs of the old key count under the new one, and
  `launched_pipeline_id` keeps the key the Run was launched with. `pipeline_id` is the library id,
  else the Pipeline's name, else `(unknown)`. `pipeline_version` is the version the Run launched
  (ADR-0088), `null` for a Run launched outside the registry or before the versions. `status` is
  the one `GET /runs/{id}` shows (`running`, `awaiting_user`, `completed`, `failed`, `skipped`,
  `halted`, `paused`), taken **before** an archive: an archived Run keeps the state it ended in
  and says `archived: true`.
- `run_events(actor, run_id)`: every event of the Run, in append order, in the frozen shape of
  `/ws` and `GET /runs/{id}/events`: `RunEvent { id, run_id, ts, kind, node_id, iter, payload }`.
  `kind` is the wire name (`node_completed`), never the core's Rust enum: ignore a kind you do not
  know, a later core adds some. The Actor of a gesture is in `payload.actor`
  (`RunEvent::actor()`); a transition nobody made has none, nor has an event written before the
  gestures named their Actor.
- `run_steering(actor, run_id)`: the **Messages de pilotage** of each attempt of an agent Node,
  one `NodeSteering` per `NodeStarted` in start order (a script Node has none; a restart on a new
  session is a second attempt of the same `(node_id, iter)`, a re-attach that resumes the same
  session stays one, and so do two starts without session identity). `node_id` is the id the Run's pipeline gives the Node, without the Node
  absorptions of Stats:

  ```json
  { "node_id": "write", "iter": 1, "harness": "claude", "interactive": false,
    "messages": 2, "unreadable": null }
  ```

  `messages` counts what a person typed into the Node's main session after its launch, read from
  its harness's transcript exactly as Stats › Performance reads it (#790): the launch prompt, the
  daemon's own messages (`[pdo-runtime]`), tool round-trips and interruptions never count.
  `messages: 0` is a readable session nobody typed in. When it cannot be read, `messages` is
  `null` and `unreadable` says why (`session not resolvable on opencode` for a harness without a
  steering source, `no session identity`, `no attributable transcript`, `no readable human turn in
  transcript`): **never `0`**, so a coverage is counted harness by harness. `interactive` says
  whether the Node expects a person, as its `NodeStarted` froze it. A transcript store that
  cannot be read makes its attempts unreadable one by one, where Stats › Performance fails its
  whole read.

The test extension of the core reads them at `GET /ext/test/history/runs?from=&to=`,
`/ext/test/history/runs/<id>/events` and `/ext/test/history/runs/<id>/steering`, and on its
command line (`pdo ext test history runs <from> <to>`, `history events <id>`, `history steering
<id>`).

## A suspended Trigger (0.8)

`trigger_suspension` receives a `TriggerRef` (`id`, `name`, `last_editor`, and since 0.26
`project`, the Projet the Trigger launches its Runs in, `None` for one in no Projet) and answers
the reason, or `None`. It is asked from the Trigger's creation on, before any fire, so an extension
judges a Trigger in its Projet as it judges every Operation on it. The answer is never stored: the
suspension lifts as soon as the extension stops giving one, and the Trigger fires again at its next
slot. While suspended:

- a due tick spends the slot without firing and records a fire `skipped-suspended` with the
  reason;
- `POST /triggers/<id>/fire` answers `409` `{"error": "trigger '<name>' is suspended: <reason>"}`;
- `GET /triggers`, `GET /triggers/<id>`, and the answers of a create or an edit carry
  `"suspension": {"extension": "<id>", "reason": "…"}`; the interface shows the Trigger switched
  off with an amber « suspended » pill, the reason in its tooltip and in the Trigger's detail.

The suspension is asked again at each read. When its cause changes outside any mutation of a
Trigger, call `Host::triggers_changed()` (0.11): an interface open on the Triggers then shows the
pill appear or go without reloading.

## Destinations de bug report (0.28)

The Bug report window sends a report of the core either to the core's public issues (opened in the
browser, always listed first) or to a destination an extension offers. `bug_report_destinations`
receives the Actor and answers its `BugReportDestination`s: an `id` unique within the extension,
a `label`, `accepts_prompts` (false by default, `accepting_prompts()`), an `icon` (an SVG it
serves, `with_icon(url)`). Offer only where the Actor may create the item: the daemon sends a
report only to a destination this hook lists for its sender. « Send to » lists them under the
extension's name; the core names them `<extension>/<id>`.

`receive_bug_report` gets the sender and a `BugReport`: the destination's `id`, a `title` (the
description's first line, shortened), the `text` (the markdown the person saw in the Preview,
edited or not), the same report section by section (`BugReportFields`: `description`, `version`,
`os`, `harnesses`, `run`, `pipeline`, `prompts`, each `None` when left out) and the `screenshot`
(`media_type`, `bytes`) when one was joined. `prompts` is only there toward a destination that
accepts them, when the person checked « Include prompts »; the daemon refuses the report
otherwise, and without a description. It runs on a blocking thread: create the item, then answer
`BugReportSent { reference, link }`. The sender's toast says « Bug report sent: <reference> » and
its « Open » follows `link`: an absolute URL, a path the daemon serves (opened in a new tab), or a
link inside the interface (`#/ext/<id>/…`). `Err(reason)` creates nothing: the window stays open
and shows the reason.

The routes are the core's: `GET /bug-report/destinations` (`{destinations, last}`), `POST
/bug-report` (`{destination, text, fields, screenshot?: {media_type, data}}`, the bytes in
base64, at most 10 MB; `200` the `BugReportSent`, `404 unknown_destination`, `400
bug_report_refused`, `502 bug_report_not_sent` with the extension's reason) and `PUT
/bug-report/last` (`{destination}`), with their commands `pdo bug-report destinations | send |
last`. The daemon remembers each Actor's last destination, which the window starts on.

## Runners (0.41)

An extension can run Runs somewhere other than inside the daemon: on another machine, in a
container, in a Pod. The core implements both ends of the runner contract, the daemon's and the
`pdo runner` mode of the binary; the extension provides what lies between them and decides where
each Run goes. Without a provider, every Run runs on the Runner embedded in the daemon, as before.

- **`Extension::runner_provider`** answers a `RunnerProvider`, asked once when the daemon wires its
  contexts; the first registered extension that provides one answers for all.
  - `assign(&AssignmentRequest) -> Assignment`: where a Run runs, `Embedded` or
    `Runner(RunnerId)`, or since 0.46 nowhere yet (`Wait`) or nowhere (`Refused`), see
    [below](#a-run-that-waits-a-run-refused-046). The request carries the Run, its Projet, who starts it, whether it is
    sandboxed, since 0.46 the harness it runs on (`harness`: the one its Agent names, an inherited
    choice resolved through the Projet, the default of whoever starts it and the instance, as a
    free node of the Run resolves it), since 0.47 every harness its nodes can launch
    (`harnesses`: `harness` first, then each other one an agent node of its pipeline resolves to,
    its own Agent or the harness it pins, once each, in name order; a Runner that lacks one would
    interrupt that node at its launch; the Pipeline Manager, started on demand, resolves its own),
    since 0.51 the nodes that run on each harness but `harness` (`harness_nodes`: harness →
    `[PipelineNode { id, name? }]`, in pipeline order, `name` absent when the pipeline gives none;
    the nodes to name in a refusal), the harness and model of every agent node (`node_models`:
    `[NodeModel { node: PipelineNode, harness, model }]`, in pipeline order, the nodes on `harness`
    included; `model` is the one the core resolves at the node's launch, from its own Agent or
    pin, the Run's, the Projet's, the Défaut of whoever starts it and the instance's; it is
    `None`, serialized as `"model": null`, when no tier names one; a node on another harness
    keeps its own model) and, on a relaunch, the Runner that was lost (`relaunch_of`).
    `Host::pipeline_harnesses` reads the same fields before the Run exists. Asked once per Run,
    after its target and sandbox are frozen and before anything of it exists, and once per
    relaunch after its Runner was lost. A sandboxed Run stays embedded whatever the answer, but a
    refusal that says it holds for it (`sandboxed_too`, below); a Run whose repository has no
    `origin` to push its branch to, whatever the answer; a panic is `Embedded`.
    `without_repository` (contract 1.11) says that the Run has no repository: any Runner whose
    `pdo` speaks the revision 12 of the runner contract makes it an empty folder. `unfit`
    (contract 1.11, `[UnfitRunner { runner, why }]`, empty at first) names the Runners the core
    found unable to carry this Run, such as one of an older `pdo` for a Run without a repository:
    named by your answer, the core tells you to `forget` the Run and asks again with that Runner
    in the list. Name another one or answer `Wait`: the Run then says `why` it waits, unless
    `wait_reason` gives a reason. Name one of them again and the Run runs on the embedded Runner,
    or is refused with `not_hosted` when that one takes no Run.
    `embedded_excluded` (contract 1.8) says that the embedded Runner does not take this Run
    ([Imposing the Sandbox](#imposing-the-sandbox-contract-18)): name one of your Runners or
    answer `Wait`; an `Embedded` answer has it wait too.
    `session` (contract 1.13) says that the Run is that of a session no Pipeline holds (a Session
    hébergée, the support agent). `holds_no_place` (contract 1.18) says that it takes no place: see
    [below](#a-run-that-holds-no-place-contract-118).
  - `would_assign(&AssignmentRequest) -> Assignment` (contract 1.18; default: what `assign`
    answers, then `forget` at once): where that Run would go if it were asked now. Reserve and
    record nothing: the Run does not exist and may never. Asked as the support agent's window
    opens, and at each change of its harness, so that a refusal reads before a question is
    written. Keep it quick.
  - `runner_name(&RunnerId) -> String` (default: the id): how people read that Runner. Asked
    with each Affectation to it and recorded with it (`run_assigned`, `runner_name`); the core
    shows it wherever it names the Runner: the Run's Info tab, a refused creation, a node's cause.
    A provider that does not implement it shows the id, as before.
  - `open_link(&RunnerId, inbound) -> Box<dyn FrameLink>`: a link to that Runner, at its first
    command and again after the link closed. Frames from the Runner go to `inbound`
    (`FrameSink::frame`), and `FrameSink::closed` says the link is gone.
  - `forget(run_id)` (default: nothing): the core dropped the Affectation it got for `run_id`,
    because the creation of the Run (or its relaunch on a new Runner) failed after it (a clone
    the Runner refused, for instance), or because it did not keep the Runner you named (a
    sandboxed Run, a repository without `origin`), or because the Run was
    [set aside](#a-run-set-aside-adr-0133). Free what you reserved for the Run (its place on the
    Runner). Never called after an `Embedded` answer, at most once per Affectation; a provider that does not
    implement it compiles and works as before.
  - `wait_reason(run_id, reader: Option<&Actor>) -> Option<WaitReason>` (unversioned yet;
    default: `None`): why `run_id`, which you had wait (`Assignment::Wait`), waits, as `reader`
    (who asked for its creation, `None` when nobody is known) reads it:
    `WaitReason { reason, remedy?, link? }`, the remedy being what to do so that it waits less
    and the link where to do it (a URL, or a link of the interface, `#/…` or `/…`, which the
    core puts under the Public URL). It speaks of one Run, to the person who created it;
    `RunnerCapacity::waiting_note` (the Capacité, below) speaks of every waiting Run, in the
    status bar. Asked once a created Run waits; `POST /runs` answers it as `waiting` beside
    `queue_rank`, and `pdo run create` prints it under « waiting for a Runner » (`Why:`,
    `To wait less:`, `Open:`; the reason and the remedy end on a full stop unless they already
    end on `.`, `?`, `!` or `…`). The core's test extension says one at `PUT
    /ext/test/runners/wait-reason` (the object as JSON, `null` for none, `{"panic": true}`).
    Since contract 1.10 the Run itself says it while it waits: `GET /runs/{id}` gives the same
    object as `waiting`, asked for the Actor who reads, its link left as you wrote it, and the
    banner of the Run shows the reason, the remedy and a button toward the link, named by
    `WaitReason::link_label` (« Open » without one).
    Keep it quick: it is on the creation's path. `None`
    says nothing more than « every Runner that can carry it is full »; a panic is `None`.
  - `no_sandbox() -> Option<String>` (contract 1.10; default: `None`): why no Runner gives a
    Sandbox now, the embedded one included ([below](#giving-no-sandbox-contract-110)).
  - `embedded_takes_runs() -> bool` (contract 1.10; default: `true`): `false`, and the core no
    longer keeps a Run on the embedded Runner by itself. A Run whose repository the Runner you
    named cannot host (no `origin` remote), or a Run without a repository of which you name an
    `unfit` Runner again, is refused with the code `not_hosted` and its reason. `Assignment::Embedded` still sends a Run there.
- **`Extension::runner_transport(&RunnerModeArgs, inbound)`**, in the `pdo runner` process only:
  the outbound link to the daemon. The binary of a distribution run as `pdo runner <args…>` asks
  its extensions; with none answering, it refuses to start. Only `manifest` and
  `runner_private_dirs` (below) are called there besides. The core reads `--root <dir>` (where Runs are cloned, `~/.pdo/runner` by default),
  `--name <name>`, `--reconnect-ms <ms>`, `--transcript-ms <ms>` (how often the transcript of
  each live node is relayed to the daemon, 2 seconds by default) and `--harness-probe-ms <ms>`
  (how often it probes the versions of its harnesses, 10 minutes by default); every argument
  reaches the extension. It reads the Runner's Dépôts de référence too: `--reference on|off` (on by default),
  `--reference-max-size <size>` (`10G` by default; `K`, `M`, `G`, `T` are powers of 1024) and
  `--reference-max-age <duration>` (`7d` by default; `s`, `m`, `h`, `d`).
  `RunnerModeArgs::reference_repos()` reads them as the core does, defaults included, into a
  `ReferenceRepos { enabled, max_bytes, max_age }`, or the refusal naming the argument it cannot
  read: use it to show the setting in the Runner's card. When the link closes
  (`FrameSink::closed`), `runner_transport` is asked again until a link opens or `--reconnect-ms`
  runs out (10 minutes by default); the sessions keep running meanwhile, and are
  ended when the process stops. Hand the frames you receive from a thread of your own.
- **What a Runner sends is not trusted with the daemon's disk.** The daemon writes the files a
  Runner ships only under the Run's artifacts and its transcripts, never through a symbolic link.
- **`RunnerFrame { protocol, body }`** is what travels. The extension carries it as it is (one
  JSON line per frame, for instance) and never reads `body`: both ends are the core's, and the
  core resends what must arrive (a node end, a completion) until the other end acknowledges it.
  While a node runs, its transcript travels too, in compressed pieces, at most one per
  `--transcript-ms` and per node: count it in the link's traffic. A Runner and a daemon of
  different builds agree at the opening on what both speak; an older one relays nothing.
  `FrameLink::send` must not block for long; answer `Err(LinkDown)` when the link is down. The
  core never calls it from a worker of the daemon's tokio runtime while it waits for the reply
  on the same thread: a `send` that hands the frame to a task of that runtime (a writer task fed
  by a channel) is safe.
  `protocol` is the version of the runner contract the link settled on at its opening: this
  core speaks 3 and 2, so a `pdo runner` of the previous version still links (and does without
  what 3 adds: the purge of the caches there and the disk report).
- **`Host::runner_lost(&RunnerId, detail)`**: the Runner is gone (its machine, its process). Every
  live node of the Runs on it is interrupted with the reason code `runner_lost`, and each of its
  Runs records the loss (`run_assigned` with `lost`); nothing is relaunched by itself, and the next
  launch of a node of such a Run moves it first. A node whose launch the Runner left unanswered (its
  link closed first) is interrupted as `runner_unreachable`, then reads `runner_lost` once you declare
  the loss. Relaunching a lost node asks for a new Affectation (`relaunch_of` set), resets the
  daemon's copy of the Run to the last commit the lost Runner pushed, and starts the node again
  on the new Runner, or on the embedded one. A Runner that comes back with its disk (the same
  name, its clone kept) resets its clone to that same commit: a commit it made but never pushed
  is dropped, the Runner and the daemon start again from the same state. Since ADR-0133, a
  Runner of protocol revision 2 also pushes the **Point de reprise** of a node at each turn end
  where it hands back (a declared wait, or any turn end of an interactive node): its work in
  progress, on a hidden ref `refs/pdo/runs/<run>/<node>/…` of the Run's remote,
  deleted when the Run ends. The new provided Runner restores it when it carries the last commit
  delivered, and a node whose harness resumes by identity gets its conversation from the daemon's
  mirror and resumes it there (`recover_node`, and Relaunch, the retry of the node), told that its
  machine was lost. Without that conversation, the node restarts as above. The Point de reprise
  holds the files git tracks only; the node's outputs (every port folder of
  `.pdo/artifacts/<node>/iter-N/`) come back from the daemon's mirror, as a Runner of revision 4
  last relayed them.
- **A Runner presumed lost that comes back** (its machine and its process never went away: a
  watchdog misjudged a silence). On `Host::runner_place_freed`, the core reaches again, through
  `open_link`, every Runner you declared lost and every Runner a live Run was lost on; a Runner
  `open_link` cannot reach yet stays lost, and the next signal tries again. At the opening of the
  link, the `pdo runner` process declares the node sessions still alive there with their
  Tentative (runner contract revision 5, in its answer to the opening; a Runner of an earlier
  build declares nothing, and nothing happens). The node whose current Tentative runs in one of
  them, interrupted by the loss of that very Runner, runs on (`node_started` with the same
  `attempt`, after a `run_assigned` naming the same Runner without `lost`): same conversation,
  nothing relaunched, no gesture. A session of an earlier Tentative (the node was relaunched
  since, there or on another Runner), of a node or Run that ended, is stopped there, only if it
  still runs that Tentative; a session of a Run unknown to the daemon is left. A node interrupted
  for another cause stays interrupted, and so does one the session cap leaves no room for (its
  session stopped). So: call `runner_place_freed` when a Runner links again; the core never
  probes a lost Runner by itself. `open_link` is called for each lost Runner at every signal: a
  provider whose `open_link` starts a fresh process for a Runner truly gone gets that Runner back
  empty (it declares nothing, and the Runs it carried stay interrupted until a gesture relaunches
  them).

What a Run on a provided Runner does differently:

- **Its branch is pushed.** The daemon pushes `pdo/run-<id>` to the `origin` of the Run's
  repository; the Runner clones it (and the secondary repositories at their pins) under its root
  and pushes again after every node. It is given each address
  [as written](#the-written-address-of-a-repository-114) (contract 1.14). Each repository is cloned through the Runner's **Dépôt de
  référence** of its `origin`: a bare repository under `<root>/.reference/`, created by the
  first Run, then updated by an incremental fetch, from which the clone is made locally. The
  access to the `origin` is checked with the Run's credentials first: refused, nothing is served
  and the clone fails as before. The Runner removes those unused for longer than
  `--reference-max-age` and the least recently used past `--reference-max-size`; `--reference off`
  clones every Run straight from its `origin` and removes what it kept. The credentials are those
  `git_env` gives the Run's creator, in the Projet of the Run (`clone` for the clones, `fetch` for
  the push and the fetch), and travel to the Runner. Both, creator and Projet, hold after a restart of
  the daemon, a relaunch or the Reprise of a Run set aside.
- **It is prepared after its creation.** Its creation answers as soon as `assign` named the
  Runner: the Run is **preparing** (status `preparing`, `run_preparing` event, `preparation:
  {runner, runner_name, phase, no_repo?}` in `POST /runs`, `GET /runs` and `GET /runs/{id}`, phase
  `cloning` then `provisioning`; with `no_repo`, a Run without a repository, `cloning` only makes its
  folder) while its branch is pushed and the Runner clones and provisions it; nothing
  of it starts meanwhile. Then `run_assigned` makes it `running` and its first nodes start. A clone
  that fails fails the Run (`run_failed` with the cause) and the provider is told to `forget` it;
  `GET /runs/{id}` then keeps `preparation_failure: {runner, runner_name, phase, no_repo?, cause,
  remedy?, code?}`, its cause and remedy apart (`code` `git_credentials_refused` for a refused clone), which
  the Run's failure banner shows and hands to the `run/failure` actions;
  stopping it ends it `halted` and the Runner frees its place; a restart of the daemon resumes the
  preparation on the same Runner. `pdo run create --wait-prepared` waits for the end of it.
- **A refused clone fails the Run by name (0.47).** When the remote refuses those credentials (the
  clone of the Run's repository or of a secondary one, the push of its branch), the Run fails with
  the sentence of a [refused Affectation](#a-run-that-waits-a-run-refused-046), its reason naming
  whose credentials which host refused while doing what (« The Run is refused: the daemon's git
  credentials were refused for git.example.com while cloning the secondary repository
  https://git.example.com/acme/lib.git. … »), its remedy the `hint` of `git_env`, else the core's
  own. `pdo run create --wait-prepared` exits `5` with it; the provider is told to `forget` the
  Run. The same sentence fails a waiting Run whose clone is refused when it leaves the queue.
- **The daemon keeps a mirror.** Its own worktree of the Run, moved to the pushed branch after each
  node: the review, the diffs and the reads work as for any Run. The outputs and the `claude`
  transcript of a node come back with its end, so validation, the inspector and the cost read the
  daemon's disk as before. While a node runs, the files of its `live/` folder are relayed at each
  beat of the Runner (what changed only, written whole into the mirror), so its live artifacts read
  there too. A Runner of protocol revision 4 relays its outputs the same way: every port folder of
  the iteration (`out/`, an image port's folder, …), `live/` and `_`-prefixed folders aside, paths
  relative to `iter-N/` (event `outputs_changed`, at each beat and before each Point de reprise,
  4 MiB per report and 8 MiB per file at most, the rest at the next beats): a node relaunched on another Runner after the
  loss of its own gets its outputs back as last relayed, and is told so. The completion still
  carries the whole iteration and prunes from the mirror's outputs what it no longer holds. A Runner
  never sends the event to a daemon below revision 4.
- **What the harness writes in stopping is kept.** The transcript a node's end ships is read while
  its session still runs, before the agent reads the answer to its `pdo complete`. A Runner of
  protocol revision 8, once the daemon reaps that session, waits for its transcript to settle (2 s
  at most), stops it, then sends what the file gained since, as one last transcript delta (`last`):
  the daemon adds it to its mirror once, after that node's end and where the mirror ends, and
  refuses any other. A Runner or a daemon of an earlier revision keeps the end's copy alone.
- **Its clone is asked before an archive.** Archiving a Run checks that its work is retained;
  for a Run on a provided Runner, the daemon asks the Runner what the Run's clone holds that its
  remote does not (`CloneState`, protocol revision 9): the uncommitted files and the commits never
  pushed of its worktree, its isolated nodes' sub-worktrees and its secondary repositories, paths
  from the run directory. The request carries the commits the daemon knows were pushed (the Runner
  pushes by URL, its remote-tracking branches stay behind). The daemon waits a few seconds at most:
  a Runner that cannot be reached, stays silent, or speaks an earlier revision makes the Run's work
  not retained (`runner_unreachable`), and the archive needs `force`.
- **What it leaves running stops (ADR-0136).** At each opening of its link and whenever one of
  its Runs ends or is archived, a Runner of protocol revision 6 is told the Runs it is still
  entrusted, each live or ended (`EntrustedRuns`), and does the *Ménage de fin de Run* of every
  other one, from its workspaces on disk (what a previous process of it left included): of a Run
  ended, its node sessions and every process whose working directory is in its workspace, its
  Pipeline Manager, its Run shell and what they launched aside, the workspace kept for a reopen;
  of a Run archived or no longer assigned to it, everything, then its workspace. `SIGTERM`, then
  `SIGKILL` ten seconds later; its log names what stopped, by Run. A Runner of an earlier revision
  is never told, and keeps what it kept. The embedded Runner follows the same rule on the daemon's
  machine. A `pdo runner` that stops ends every session on its socket and every process left in
  its workspaces before it exits.
- **The files a command names travel with it.** `pdo page mount` sends the page's folder and `pdo
  ext <id>` the files its arguments name (50 MB per command at most): the daemon mounts its own
  copy of the page, and runs the extension's command line in a copy of the caller's working
  directory holding those files, an absolute argument moved there. An extension reads a path it
  is handed as it always did. Only whole arguments naming a regular file are sent (not
  `--flag=path`), and a file the command writes under its working directory lands in that copy,
  removed once it answered.
- **The agent's API is relayed.** `pdo runner` serves the daemon's API on its loopback and hands
  it to the sessions as `PDO_DAEMON_URL`; each call goes through the link and is answered by the
  daemon's router (identification, admission and authorization unchanged), exit codes included.
  A `pdo complete` asked while the link is down is answered `202` after a while and applied once
  the link is back.
- **The terminal is relayed.** The browser's terminal of such a session is attached on the Runner
  and piped through the link; the pilot and the spectators are still decided by the daemon.
- **Its build caches are purged there.** At the end of the Run, and on `purge_caches`, the Runner
  removes the caches of its clone (directories with a valid `CACHEDIR.TAG`), as the daemon does
  for its mirror. A Runner of protocol 2, lost or unreachable leaves its purge undone: the daemon's
  log says so, and `purge_caches` answers it under `runner` (`done: false`, `reason`).
- **Its disk is reported.** With its heartbeat, the Runner sends the filesystem that holds its
  root and the footprint of each clone (measured every `--disk-measure-ms`, 5 minutes by
  default, and after a purge): `GET /disk/health` and `pdo disk` show it per Runner, and its
  level counts in the global one.
- **A session takes the time it needs to start.** From the node's `node_started` until the
  Runner answers its launch (or the launch fails or times out), the session is *en lancement*:
  the liveness sweep counts it alive, however slow the Runner is to create it. A node stopped or
  restarted meanwhile leaves nothing behind: the Runner handles the gestures on one session
  (launch, resume, kill, stop, reap) one at a time, in the order they arrive, and the daemon
  stops a session whose launch answers once its Tentative is no longer current. A session whose
  Run is forgotten while it launches is stopped as soon as it exists.
- **A session's death says its machine.** A Runner of protocol revision 6 sends the memory
  available, the free swap and the state of its tmux server with its heartbeat and with the death
  of a session (`session_ended`, `sessions_probe`, field `host`): the node's `session_died` cause
  says them (« … (memory available 812 MiB, swap free 0 MiB, tmux server alive) ») and its
  `node_interrupted` payload keeps them under `diagnostics`. A Runner of an earlier revision sends
  none: they are left out, never replaced by the daemon's.
- **A port mount reaches the Runner's loopback.** A Runner of protocol revision 7 opens a port
  stream when the daemon asks it (`port_open`): a TCP connection to `127.0.0.1:<port>` of its own
  machine, never another host, whose bytes travel on the link in chunks of 64 KiB, each
  acknowledged once written, at most 4 unacknowledged per connection. The extension carries those
  frames as any other, unread. The port mount of a Run on a Runner of an earlier revision answers a
  502 asking to update its `pdo`.
- **It keeps the private folder of each Run** (protocol revision 11, [the launch of a
  Node](#the-launch-of-a-node-08)). `pdo runner` makes it when the Run is prepared, checks it before
  each session, writes its path in the variables that name it, and removes it once the Run is
  archived, forgotten or entrusted to it no more, its sessions and processes stopped first. By
  default it is `<root>/.private/<run id>`, `0700`, made by the user `pdo runner` runs as: there is
  nothing to write when the sessions run as that user. A Run that ends without being archived keeps
  its folder, since it can be reopened.
  - **When the sessions run as another Unix user**, that default belongs to the wrong one. Return a
    `RunnerPrivateDirs` from `Extension::runner_private_dirs(&RunnerModeArgs)`, asked once in the
    `pdo runner` process before its link opens (the first extension that returns one wins; a panic
    refuses the start). Your extension does the work with the rights it has (`sudo`, a helper): the
    contract supposes nothing about who owns the folder, and the daemon never learns its path.
  - `create(run_id) -> Result<PathBuf, String>`: make the folder if it is not there, owned by the
    user of the sessions, `0700`, one for each Run and outside its workspace, and answer its
    absolute path. Called at the preparation then before every session, so a folder already there
    keeps what it holds. `Err(reason)` fails the preparation or the launch with that reason.
  - `remove(run_id) -> Result<(), String>`: remove the folder and all it holds, `Ok` when there is
    none. On `Err`, the Runner logs the reason, keeps the Run's workspace, and calls it again the
    next time the daemon tells it the Runs it is entrusted (its link opens, a Run ends or is
    archived).
  - Both may be called by a process started since on the same root: find the folder from `run_id`
    alone. Both run on a blocking thread, and a panic counts as an `Err`.
  - The archive of a Run does not wait for its Runner: a Runner that is down removes the folder, as
    the workspace, when it links again on the same root.
- **It keeps the secrets given to each Run** (*Secrets confiés*, protocol revision 11). A person
  gives a Run a secret while it runs (`pdo secret set <NAME>`, `PUT /runs/{run_id}/secrets/{name}`);
  a Node uses it with `pdo secret exec <NAME> -- <command>`, which reads the file
  `pdo-secrets/<NAME>` (the constant `RUN_SECRETS_DIR`) of the Run's private folder: the value and
  nothing else, `0600` in a folder `0700`, both owned by the user of the sessions. Keep your own
  files of a Run elsewhere in the folder. The value travels in a frame of the link, which the
  extension carries unread as any other: a transport that logs its frames would log it.
  - With the default folder, there is nothing to write. A `RunnerPrivateDirs` that makes the folders
    itself keeps the secrets too, by three methods; without them, a secret given to a Run of that
    Runner is refused with a reason.
  - `put_secret(run_id, name, value: &[u8]) -> Result<(), String>`: write the file whole or not at
    all, over the one of that name. `name` holds only letters, digits and `_`. Hand the value to what
    writes as the other user on its standard input, never on a command line, and never put it in a
    log nor in the reason of an `Err`, which the person who gave the secret reads.
  - `secret_names(run_id) -> Result<Vec<String>, String>`: the names of the files there, none
    without a folder.
  - `remove_secrets(run_id) -> Result<(), String>`: erase them all and leave the rest of the folder,
    `Ok` when there is none. Called when the daemon tells the Runner that the Run ended, before its
    processes are stopped, and again with each later list while the Run is held. An `Err` is logged;
    `remove` erases them with the folder.
  - **A Run that changes Runner takes its secrets along**: the daemon keeps a copy in the private
    folder of the Run on its own machine until the Run ends, and calls `put_secret` for each on the
    new Runner before the first session. A secret the Runner cannot keep then refuses the launch.
  - A Runner of an earlier revision is sent none: the gift is refused, asking to update its `pdo`.
  - The three are called as `create` and `remove` are: on a blocking thread, a panic counting as an
    `Err`, from a process that may have started since.
- **Its harnesses are declared.** A Runner of protocol revision 10 probes the harnesses installed
  on its machine (each one of the registry, embedded or declared in its `~/.pdo/harnesses/`, whose
  binary is on its harness `PATH`: `<binary> --version`) at its start, every `--harness-probe-ms`
  (10 minutes by default, `0` never) and before each launch of a node, in the background. Its
  answer to the opening of a link declares what the last probe read (`harnesses`); a probe that
  reads something else sends the whole new set (event `harness_versions`), which replaces the
  previous one; an unchanged probe sends nothing. So a harness updated on the Runner's machine is
  seen without restarting `pdo runner`, within the probe period or at the next node. A binary that
  does not answer keeps the version it last answered; one no longer installed is dropped.
  `Host::harness_versions` reads them. A Runner of an earlier revision declares none.
- **`RUSTC_WRAPPER` follows the Runner.** A node's session exports `RUSTC_WRAPPER=sccache` when
  sccache is on the `PATH` of the Runner that launches it, whatever the daemon's.

A Session hébergée and the support agent are Runs of one agent: `assign` is asked for them as for
any other, with `session` set.

### A Run that holds no place (contract 1.18)

The support agent of a person must open when the instance is full: that is when it is needed.
Its Run asks for its Affectation with `holds_no_place` set (`session`, `without_repository` and no
Projet with it), at its opening and each time it resumes after it was set aside. For such a
request:

- **Count it nowhere**: neither in the places of a Runner, nor in the Capacité you give, nor in
  your queue. Name a Runner even when every place is taken, and keep the Runs that wait where
  they are.
- **Never answer `Wait`.** With no Runner able to carry it, answer `Refused` saying why: its person
  reads the reason and the remedy in the window, before writing a question. The core takes a `Wait`
  as a refusal (`no_runner`), then tells you to `forget` the Run. Resuming, the agent
  stays set aside and says why.
- **Say when only the harness is missing**: a refusal of code
  `AssignmentRefusal::HARNESS_NOT_CARRIED` (`harness_not_carried`) reads « No Runner carries
  <harness> », and choosing another agent lifts it. Any other code reads « The support agent has
  no Runner to run on », with your reason.
- It ends and is forgotten as any Run is. Idle, it is set aside by the core itself, and its
  Reprise comes with `previous_runner`.

On the embedded Runner it takes no slot of the session cap either.

### A Run that waits, a Run refused (0.46)

`assign` has two more answers, for a provider that knows when its Runners are full or when none
of them can carry a Run. A provider that never gives them behaves as before; one that matches
`Assignment` exhaustively adds the two arms.

- **`Assignment::Wait`**: every Runner that could carry the Run is full or away. At its creation
  the Run is created (its journal, its branch in the daemon's repository, its mirror worktree, its
  `run_waiting_for_runner` event) and **waits**: status `waiting_for_runner`, nothing of it starts,
  no node, no Pipeline Manager. Reserve nothing for it. The Run waits as long as it takes (no
  timeout), through a restart of the daemon, and stopping it (`cancel_run`) ends it `halted`
  without starting anything. `POST /runs` (its `201`), `GET /runs` and `GET /runs/{id}` give its
  place in the queue, `queue_rank` (`1` for the next to leave it), and `pdo run create` says it
  waits. A Run stopped while it waited never had a Runner: it cannot be reopened in place
  (`409`, `GET /runs` and `GET /runs/{id}` give `never_had_a_runner: true`); Retry all asks
  again. A Run that left the queue started then: `GET /runs` and `GET /runs/{id}` give that
  moment, `left_queue_at`, its `started_at` staying its creation.
- **`Host::runner_place_freed()`**: a place on one of your Runners may have freed (a Run ended,
  a Runner connected). The core reaches again the Runners declared lost ([above](#runners-041))
  and asks again for the Affectation of the waiting Runs, oldest first
  (`AssignmentRequest::waiting` set), up to the first one that still waits: the next ones wait
  behind it. One that gets a Runner leaves the queue (`run_assigned`; its branch pushed and cloned
  there, provisioned as at a creation) and starts as its creation would have; one on the embedded
  Runner starts there. Cheap and idempotent: call it whenever in doubt. The daemon walks the
  queue once at its start, and after each Run that starts waiting, too. A new Run is asked
  directly at its creation (`waiting` unset): to keep a Run you made wait ahead of it, answer
  `Wait` to new Runs while some of yours still wait.
- **`Assignment::Refused(AssignmentRefusal { code, reason, remedy })`**: no Runner can carry the
  Run. At its creation the Run is **not created**, nothing is pushed: `POST /runs` answers `409`
  `{"error": "The Run is refused: <reason>. <remedy>", "code": "run_refused", "refusal": {"code",
  "reason", "remedy"}}` (no second full stop when `reason` ends with one), `pdo run create` exits
  `5` with that same sentence, and a Trigger's
  fire is recorded `refused` with your `reason` and `remedy` (its view says « Last fire refused »).
  `code` is yours, stable, for a program to branch on; `reason` and `remedy` are read by people.
  A waiting Run refused when asked again fails with the `error` sentence.
- A sandboxed Run stays on the embedded Runner whatever the answer, but a refusal built with
  `AssignmentRefusal::for_sandboxed_too()` (contract 1.8, field `sandboxed_too`, `false` by
  default): it is refused like any other. Use it when the reason does not depend on the Runner, for
  instance no credentials to run its agents with. An earlier PDO ignores it. On a relaunch
  after a loss (`relaunch_of` set), `Wait` and `Refused` refuse the relaunch with why; the node
  stays interrupted and can be relaunched again later.

### Giving no Sandbox (contract 1.10)

Only the embedded Runner gives a Sandbox. A provider whose embedded Runner takes no Run says it with
`RunnerProvider::no_sandbox()`: a clause without its full stop, such as « no Runner here gives one:
they already isolate their agents ». While it answers one:

- **A Run whose creation asks for a Sandbox is refused** before `assign` is asked, with the `409`
  `run_refused` of a refused Run ([above](#a-run-that-waits-a-run-refused-046)), its
  `refusal.code` being `no_sandbox`. The core writes the reason, which names whose choice it is,
  the profile and your clause: « This Run asks for a Sandbox (full), and … », « This Trigger asks … »,
  « The default of the instance asks … ». The remedy says where to choose « Off ». A Trigger's fire is
  recorded `refused` with both.
- **New Run says it first**: `GET /settings` gives your clause as `sandbox_unavailable` (`null`
  otherwise); the form shows the sentence under its Sandbox, with « Remove the Sandbox », and
  greys Run.
- A Run already in its Sandbox goes on. An answer is asked at each creation: nothing to signal.

The core's test extension answers one at `PUT /ext/test/runners/no-sandbox` (`{"why": "…"}`, `null`
for none).

### Imposing the Sandbox (contract 1.8)

`Host::impose_sandbox(Some(SandboxFloor::Sandboxed))` says that the daemon's machine only takes
Runs in a Sandbox. `SandboxFloor` has one rung, `Sandboxed` (`"sandboxed"` on the wire): any staging
profile meets it, since a profile says what a Sandbox contains and none isolates more than
another. The enum is `non_exhaustive` and ordered: when several extensions pose one, the highest
holds, and every extension that poses that one is named.

- **State it in each `start`, `None` included.** It holds until you lift it (`impose_sandbox(None)`)
  or your extension is removed; the core reads it again at each placement, so posing or lifting it
  needs no restart. A daemon that restarts forgets a compiled extension's, whose `start` runs before
  any Run is placed. It puts back an installed one's before placing any Run, since its process
  answers later: the floor holds meanwhile, and while the process is down. A `start` that says
  nothing lifts nothing, so a version that no longer imposes the Sandbox has to lift it.
- **It applies where the Run is placed**, not when it is created, whichever way it was created
  (JSON, multipart, a Trigger's fire). On a provided Runner nothing changes. On the embedded
  Runner:

  | The Run's mode | On the embedded Runner |
  | --- | --- |
  | a staging profile, chosen or by default | runs in it, as before |
  | `off` by default, nobody chose | runs in the profile `full`, `sandbox_imposed_by` naming who imposes it |
  | `off` chosen, on the Run or its Trigger | is not taken: the Run is created and waits for a provided Runner |

  A Run without repository only runs on the embedded Runner: with `off` chosen it waits until the
  floor is lifted. A Run already placed keeps its mode. One that started `off` on a provided Runner
  that is lost cannot be relaunched on the embedded one: the relaunch is refused with why.
- **A Run it makes wait** is a waiting Run ([above](#a-run-that-waits-a-run-refused-046)), except
  that the Runs behind it do not wait for it. `POST /runs` gives why in `waiting`, unless the
  provider's `wait_reason` says something. Lifting the floor asks the waiting Runs again.
- **Without Docker** a Run raised so fails with the cause, as any sandboxed Run does; it never
  falls back to the host.
- **Reading it**: `GET /settings` gives `sandbox_floor`, `null` or `{"profile": "full",
  "imposed_by": [{"id", "name"}]}`. New Run shows « Imposed by <name> » with the `name` of your
  manifest, words « Default » and « Off » by what they lead to, and warns when Docker is missing.

It bears on every Run, those of the Sessions hébergées and of the support agents included. It does
nothing by default and with the `NeutralHost`. The
core's test extension poses it at `PUT /ext/test/sandbox-floor {"floor": "sandboxed" | null}`.

### A Run set aside (ADR-0133)

A Run whose nodes all wait for a person holds its place on a Runner for nothing. **Setting it
aside** gives that place back: the core pushes the Point de reprise of each node that waits,
checks that the daemon's mirror holds its conversation, stops its sessions (its nodes' and its
Pipeline Manager's), then tells you to `forget` the Run and asks the waiting Runs again (as
`runner_place_freed` does). Its nodes still wait for a person, marked set aside (`set_aside: true`
on the node, `set_aside: {since, runner, runner_name, phase, …}` on the Run in `GET /runs` and
`GET /runs/{id}`, and on `/ws`); its status, its alerts and the Inbox do not change. A restart of
the daemon reads it back as it was. A Run de session is set aside the same way since contract 1.17:
[A session set aside](#a-session-set-aside-117) says what its extension reads.

- **`Host::set_aside_run(SetAsideRequest) -> SettingAside`**: set the Run aside. A future, `Ok(())`
  once it is, or `Err(SetAsideRefusal { code, reason, node_id })`, the Run left as it was on its
  Runner. `SetAsideRequest::new(run_id).with_turn_delay(Some(delay))` grants a node at work
  `delay` to end its turn (at most `SET_ASIDE_MAX_TURN_DELAY`, 30 minutes): the core waits for
  it, then refuses if it did not. The core never sets
  a Run aside by itself; a person does it too (`POST /runs/{run_id}/set-aside {"turn_delay_secs"?}`,
  `pdo run set-aside <run> [--turn-delay <secs>]`, verb `set_aside` on the Run). A host that does
  not implement it (the default) refuses with `set_aside_failed`. The refusal codes, stable:

  | `code` | why |
  | --- | --- |
  | `run_not_found` | no such Run (`404` on the route) |
  | `already_set_aside` | the Run is set aside already |
  | `not_live` | the Run is neither running nor awaiting a person |
  | `sandboxed` | a sandboxed Run stays on the embedded Runner |
  | `embedded_runner` | the Run is on the embedded Runner: no place to give back |
  | `node_cannot_resume` | a live node cannot resume its conversation: a `script` node, or a harness that does not resume a session by its identity (`node_id` names it) |
  | `conversation_missing` | the daemon's mirror lacks the conversation of a node (`node_id`) |
  | `node_working` | a node is at work, waits for a session slot, was answered meanwhile, or the Run is between two nodes, and no delay was granted |
  | `turn_not_ended` | a node at work did not end its turn within the delay |
  | `set_aside_failed` | the Point de reprise was not pushed, or the host sets nothing aside |

- **Its Reprise.** An answer to one of its nodes (the Réponse, `Host::write_to_node`), Resume
  (`resume_run`, `pdo run resume <run>`) or a message to its Pipeline Manager asks for it. The
  core asks for its Affectation again with `AssignmentRequest::previous_runner` set to the Runner
  it left: answer that Runner to keep it there, another one to move it, `Wait` to make it wait.
  A Run that waits to resume goes **ahead of the new Runs**: each walk of the queue
  (`runner_place_freed`) asks for the Runs that wait to resume first, in the order their Reprise
  was asked, then the others. On a Runner, the Run takes its Point de reprise and each
  conversation back there, and each session resumes by its identity, told that it changed
  machine; the answer is kept until then and delivered in that first message, which lifts the
  node's wait (a session back without an answer waits again). An answer that comes while the
  sessions are brought back waits for them, then reaches the live session. Its Pipeline Manager
  resumes only when someone writes to it or starts it, which resumes the Run first (`409` while
  the Run waits for a Runner). Nothing else launches in a Run set aside. `Embedded` or `Refused`
  refuses the Reprise: the Run stays set aside, `set_aside.refusal` says why.
- **A Run that ends set aside** (cancelled, say) is no longer set aside, and is on no Runner.
  Whatever starts it again (a Retry, a reopen, a Start, its Pipeline Manager) asks for its
  Affectation first, with `previous_runner` as its Reprise would have, and brings its Point de
  reprise back there. `Wait` or `Refused` refuses that gesture, and the Run stays ended.
- **A Run without a repository** (contract 1.11) has no Point de reprise of its folder: back on
  the Runner it left, it finds its files there; on another one, an empty folder. Its conversation,
  its inputs, its outputs and its live artifacts follow in both cases. Its agents are told at
  their launch to write what matters in their live artifacts, and in the first message of the
  Reprise that the folder is empty.

### A Runner drained (ADR-0133)

A Runner you retire (an update, a smaller cluster, a Spot notice) **drains**: it takes no new Run
and its Runs leave it without anyone's gesture. Each of its Runs is set aside as above, a node at
work given a delay to end its turn. A node still at work at the deadline is **cut**: its session
stops, its Run is set aside (`set_aside.cut` names the node) and resumed at once by a new
Affectation (`previous_runner` names the Runner that drains), without waiting for an answer; its
session reads first that its last command may have been cut, and carries on. A Run between two
nodes (its node ended its work during the Drain) moves the same way: the Point de reprise of the
last node done carries that work, and its next node launches on the new Runner. While a Runner
drains, nothing launches there, and an Affectation you answer with it is overruled: the core tells
you to `forget` the Run and it waits for another Runner (a Reprise says so: `set_aside.waits_because`
names the Runner that drains). The waiting Runs are asked again once the Drain ends, and when you
declare a Runner lost (`runner_lost`), without waiting for a `runner_place_freed`. Right after an
Affectation was overruled that way, the walks of the waiting Runs pause for one second: a provider
that names the Runner again at each walk, and signals a place at each `forget`, is asked about once
a second; the warning is written once per Run and per Drain. The pause holds every walk, whichever
Runner freed a place: a walk waits one second at most.

- **Two triggers.** The Runner's own stop signal: `pdo runner` catches `SIGTERM`, announces the
  Drain to the daemon (`--drain-turn-ms`, 60 000 by default, the delay for a node at work), refuses
  every new launch, and stops once the daemon says it is drained, or after the delay plus
  `--drain-grace-ms` (30 000), or at once without a link. No Run is placed on it until a **new
  process** of it links (a new Instance: each `pdo runner` says its own in its `Welcome`), or until
  you declare it lost. The core asks which process answers only when you name that Runner in an
  Affectation: it opens a link through your `open_link` then, never otherwise, so it starts
  nothing on its own. Fail `open_link` at once for a Runner that is not connected: the walk of
  the waiting Runs waits for it. The same process linking again (a cut link) keeps the Drain; a new one lifts
  it: the Runner takes the Run you named, a Run set aside resumes there, and the waiting Runs are
  asked again. Once the Runner is back, a `runner_place_freed` is enough: each Run that waits for
  it is asked again, and you name it. Or you: **`Host::drain_runner(DrainRequest) ->
  DrainingRunner`**, `DrainRequest::new(runner).with_turn_delay(delay)` (`DRAIN_TURN_DELAY`, 60 s,
  by default; at most `SET_ASIDE_MAX_TURN_DELAY`). It answers a `DrainReport` once every Run left:
  `set_aside`, `cut`, `moved` (between two nodes), `ended`, and `stayed` with each refusal (a node
  that cannot resume its conversation keeps its Run there). The Runner stays up; whether it takes
  Runs again is your decision (answer `assign` with it). While a Drain you asked is under way, no
  link lifts the Runner's Drain, even one on its stop signal.
- **What you hear.** `RunnerProvider::runner_draining(runner, RunnerDrain { cause, deadline, runs })`
  before any Run leaves (`DrainCause::Signal` or `DrainCause::Asked`), then
  `RunnerProvider::runner_drained(runner, DrainReport)`, and, for a Drain on the stop signal, once
  a new Instance answers, `RunnerProvider::runner_drain_lifted(runner)`: show the Runner as taking
  Runs again. A Drain you asked is never lifted by a link. All three do nothing by default.
- **The sessions a previous process left.** A `pdo runner` that starts first stops every session a
  previous process left on its root (a process killed by `SIGKILL` leaves its tmux server running;
  read in UTF-8 whatever the locale it starts with),
  then asks your `runner_transport`, whose `RunnerModeArgs::inherited_sessions_stopped()` says how
  many, zero included: declare it at your link's opening. A new process that declares it proves the
  loss of the previous one (its agents no longer write); `None` (a session that could not be
  stopped, or a `pdo runner` older than this seam) proves nothing. Its `Welcome` carries the same count.
- **Relaunch a node you proved lost.** `Host::relaunch_node(NodeRelaunch::new(run_id, node_id,
  reason)) -> NodeRelaunching` is « Relaunch node » without a person: the Run moves to the Runner a
  new Affectation names (`relaunch_of`), the node resumes its conversation from its Point de reprise
  (`RelaunchMechanism::Resumed`) or restarts (`Restarted`). The journal records your `reason`
  (`node_relaunch_asked`). Only a node its Runner's loss interrupted, at work or while it launched:
  refused with a `SetAsideRefusal` whose code is `node_not_interrupted` (a node at work, or one a
  person stopped), `node_not_found` or `relaunch_refused`. A Run that ended (cancelled, failed,
  completed, skipped, archived) stays ended, also when it ends while the relaunch is under way:
  `relaunch_refused`, its reason naming the Run's status. Only a person reopens it (« Relaunch node
  »), so read the Run's status before you retry on that code. The core never calls it itself
  (ADR-0049): counting relaunches, and deciding that a silence is no proof, are yours.

### The Capacité of your Runners (unversioned yet)

The status bar's gauge counts the sessions of the daemon's machine on its session cap, which says
nothing of the places of your Runners. Give their **Capacité** and the gauge shows it instead, in
Runs: the Runs that hold a place on the places, the lost Runners, the Runs that wait.

- **`RunnerProvider::capacity() -> Option<RunnerCapacity>`**: read with every `GET /sessions` (a
  page's poll, a Run's event): answer from memory, quickly. `None` by default: the gauge shows the
  sessions, as before. A panic is `None`, with a warning in the daemon's log.
- **`RunnerCapacity { busy, places, waiting, lost, link, waiting_note, runners }`**, every number in
  Runs, shown as you give it (the core computes nothing from them); `link` and `waiting_note` left
  out of the JSON when `None`:
  - `busy`: the Runs that hold a place, on any Runner, one lost or draining included; it may pass
    `places` for a moment (a Drain), and the gauge turns amber once `busy >= places`;
  - `places`: the places of the Runners that take Runs (an elastic pool counts its ceiling);
  - `waiting`: the Runs that wait for a place (« · N waiting », no Run named); `waiting_note`: an
    optional sentence after « N Runs waiting for a place », for a wait that looks contradictory
    (places free that cannot carry these Runs); why one Run waits, told to who created it, is
    `RunnerProvider::wait_reason`;
  - `lost`: the Runners lost (« · N lost », in red);
  - `link`: where a click on the gauge goes, a deep link of the app (`#/ext/<id>/settings/page`);
    the foot of its tooltip names a page of yours by its label (« Click: Settings › <label> »);
  - `runners`: one `RunnerCapacityLine { name, state, tone, busy, places }` per Runner, in the
    order to show them in the tooltip: `state` is a label people read, `tone` the colour of its
    mark (`RunnerCapacityTone::Done`, `Running`, `Failed`, `Skipped`; `Failed` colours the label
    too), `places` `None` for a Runner that takes no Run (shown `busy/—`).
- **`Host::runner_capacity_changed()`**: what `capacity` answers changed. The core announces
  `{"type": "runner_capacity_changed"}` on `/ws` (and to every extension's `on_event`), and the
  status bar reads `GET /sessions` again, once per window of events. Cheap: call it at each
  change (a Run placed or forgotten, a Runner linked, lost, draining). Nothing by default.
- **`GET /sessions`** gains `capacity`, the object above, only when `capacity()` gives one; `live`
  and `cap` keep counting the sessions of the daemon's machine, which the tooltip shows
  (« Daemon machine: x/y sessions »). The session cap and the admission of the nodes do not change.

The core's test extension gives one at `PUT /ext/test/runners/capacity` (the object as JSON,
`null` for none).

## The credentials of a git operation of the daemon

The daemon reaches a remote itself for four gestures, each for an Actor. `git_env` receives a
`GitOperation` and answers a `GitEnv`, the variables added to git's environment for that
operation and a short `label` naming what they provide:

| `kind` | The operation | Its Actor |
| --- | --- | --- |
| `clone` | the full clone of a repository added by its URL; with an extension installed, also the check (`git ls-remote`) that the remote answers before a clone already on disk is reused | who adds it |
| `fetch` | the fetch of one remote of a repository (New Run, its synchronisation, the creation of a Run), asked for each of its remotes | who opens, syncs or creates |
| `skills` | the shallow clone of a Source de skills, to scan or import it | who scans or imports |
| `trigger_fetch` | the fetch of one remote before a Trigger fires, asked for each | the Trigger's last editor, else the Trigger itself |

`GitOperation` also carries `project` (the Projet of the operation: the target of a clone, the
one Projet holding the fetched repository, the Trigger's, the one a Run on a provided Runner was
launched in; `None` outside a Projet), `url` (the remote as git is given it) and the
[addresses](#the-written-address-of-a-repository-114) it reaches. The clone captures its Actor's
environment with the request: it runs in the background.

- **Off every argv.** The variables reach git's environment only, never a command line. Hand a
  secret through a credential helper: `GIT_CONFIG_COUNT`, `GIT_CONFIG_KEY_<n>` and
  `GIT_CONFIG_VALUE_<n>` (the helper), and the secret under a name of its own that the helper
  reads. Never write it inside the helper's command, which git hands to a shell.
- **One operation per remote (contract 1.12).** A repository with several remotes is fetched one
  remote at a time, side by side: `git_env` is asked for each, with **its** `url`, and what it
  gives reaches that remote only. A remote that refuses does not keep the others from being read.
  Before 1.12 it was asked once, for `origin`, and git read every remote with the answer.
- **Scope the helper to its host.** A remote may redirect to another host, and a PDO before 1.12
  reads every remote with one environment. Key the helper by URL
  (`credential.https://git.example.com.helper`), or have it answer only for the `host=` it is
  asked about, so a secret never reaches another host.
- **The core keeps its own.** `GIT_TERMINAL_PROMPT=0`, `GIT_ASKPASS`, `SSH_ASKPASS_REQUIRE=never`,
  the operator's `GIT_SSH_COMMAND` in batch mode and `LC_ALL=C` are never overwritten: such a
  name is dropped with a warning, as is a name that is no shell identifier. The first registered
  extension wins a name; a panic adds nothing. Called on the request path: keep it quick.
- **A refusal is named, never retried.** With variables given, a remote that refuses them fails
  the operation with « The credentials provided for <Actor> (<label>) were refused for <host> »,
  git's words after it; the daemon's own credentials are not tried. Without any, it reads « The
  daemon's git credentials were refused for <host> ». The Actor is its display name.
- **The hint says what to do (0.47).** `GitEnv::hint` is the sentence that ends that message:
  « … were refused for <host>: <git's words>. <hint> ». It is read whether or not the extension
  gives variables, so a refusal of the daemon's own credentials can say, for instance, where to
  store a token. The first extension, in registration order, that gives a non-blank one wins;
  without any, the message ends with git's words, as before.

With no extension answering, git runs with the daemon's credentials as before. The update of PDO
and the `docker pull` of the sandbox image never ask: they are the instance's.

### The written address of a repository (1.14)

The git settings of a machine may rewrite an address before git reaches it
(`url.<base>.insteadOf`, `pushInsteadOf`): another host, another protocol. A `GitOperation` says
both, so an extension can choose which one its variables are for:

| Field | What it holds |
| --- | --- |
| `address.written` | the address as the repository's configuration has it (`remote.<name>.url`, or `pushurl` for a push), or as it was typed, no setting applied |
| `address.effective` | where the settings of the daemon's machine send the operation, when no variable comes with it; absent when that is the written address |
| `other_addresses` | the same two fields for each other remote the gesture reaches: the ones fetched beside this one, each with an operation of its own, and the submodules of the repository; absent when there is none |
| `url` | unchanged since before 1.14, the URL git is given: for a fetch or a push the daemon makes, the one `git remote get-url` (`--push`) says, which is `effective` (else `written`) but for the case below; for a clone, `written` |

```json
{ "actor": { "kind": "local_operator" }, "project": "p1", "kind": "fetch",
  "url": "https://mirror.example.com/acme/app.git",
  "address": { "written": "git@git.example.com:acme/app.git",
               "effective": "https://mirror.example.com/acme/app.git" },
  "other_addresses": [{ "written": "https://git.example.org/acme/lib.git" }] }
```

`address` is absent for a guard, and from a PDO before 1.14. An extension built for an earlier
contract reads the fields it knew and ignores these.

- **Without a variable, the machine's settings apply**, as before: an extension that gives none
  changes nothing.
- **`effective` may differ from `url` for a push.** The daemon pushes the branch of a Run on a
  provided Runner by its URL, and git applies `pushInsteadOf` to a URL, not to a remote that has a
  `pushurl`. With both, `url` is the `pushurl` and `effective` is where the push goes; the fetch of
  the same branch, which `pushInsteadOf` leaves alone, has no `effective`.
- **To reach the written address**, give a rule that rewrites it into itself, through
  `GIT_CONFIG_COUNT`: `url.<written>.insteadOf` = `<written>`, and `url.<written>.pushInsteadOf` =
  `<written>` for a push. git applies the longest rule that matches, so it wins over a rule on a
  host or an organisation. Between two rules of the same length, the first one read wins, and the
  files are read before the variables: a machine's rule on the whole address stays. Setting
  `GIT_CONFIG_GLOBAL` (and `GIT_CONFIG_NOSYSTEM=1`) leaves the machine's files out, with everything
  else they hold; the repository's own configuration is still read.
- **Do it for `other_addresses` too**: git fetches a submodule that moved with the variables of the
  remote it came with. A remote fetched beside this one is asked about on its own.
- **A Runner is given the written address.** The `clone` of a Run on a provided Runner, and that of
  its secondary repositories, has `url` = `address.written`: the settings of the daemon's machine do
  not follow the Run, those of the Runner's machine apply there. `effective` still says where the
  daemon's machine would send that clone: a read, so `pushInsteadOf` alone gives it none, even when
  the push and the fetch of the same branch have one. The variables given for that `clone` also
  serve the pushes the Runner makes to it.
- **A refused fetch or push names the host git went to**: the written one once the variables undo
  the rewriting. A refused clone names the written one.

### The guard of a Trigger

A guard is a command that runs on the daemon's machine, so writing one is an Operation of its own
(contract 1.10): `trigger` × `write_guard`, asked besides the one on the Trigger, in the same
Projets.

| Gesture | Asked, in order |
| --- | --- |
| create a Trigger with a guard | `trigger` × `create`, then `write_guard` (no target) |
| set, change or remove the guard | `trigger` × `update`, then `write_guard` on the Trigger; moved to another Projet by the same edit, in each |
| change the repository of a Trigger that has a guard | `trigger` × `update`, then `write_guard` on the Trigger, in the same Projets as above |
| try a guard | `trigger` × `test_guard`, then `write_guard` (no target) |
| edit anything else, the guard and the repository left out or sent back as they are | `trigger` × `update` alone: the guard is untouched |

A guard runs in the repository of its Trigger, so what allows it there says nothing of another one.
Its Projet does not decide that place: moved to another Projet with the same repository, the guard
is not asked about.

Refused, nothing is saved nor run, and the caller reads the Phrase de refus. The interface locks
the guard, and the repository of a Trigger that has one, says that sentence under it and how to make the same check from the pipeline; the rest
of the Trigger is still edited. A guard in place keeps running whoever wrote it. The audit journal
has a row for each: `trigger.guard_set`, `guard_changed`, `guard_removed`, `guard_tested`, with who
did it. A try is never announced as `write_guard` applied: it writes none.

A Trigger's guard acts for whoever answers for the Trigger. Before it runs, `git_env` is asked
with the `kind` `guard`: its Actor is the Trigger's last editor (else the Trigger itself), its
`project` the Trigger's Projet, its `url` the path of the target repository (the guard's
`PDO_TARGET_REPO`), and its `guard` names the execution (`GuardRun`: an `id` unique to it, the
`trigger_id`). The dry-run (`POST /triggers/guard/test`) asks the same for who runs it, in the
`project_id` it carries (`trigger` × `test_guard` is then judged in that Projet), with no
`trigger_id`.

The variables reach the guard's shell (`sh -c`) and what it starts, never its argv; the rules
above hold, and `PDO_TARGET_REPO` stays the core's. A token handed to a guard, `PDO_TOKEN` for
`pdo` to act as its Actor in its Projet for instance, lives as long as the guard: when the guard
ends, `guard_ended` receives a `GuardEnd` (the same `GuardRun`, the Actor, the Projet and the
`outcome`: `passed`, `skipped`, `failed`, `timed_out`) and revokes it. It is called once per
guard, whatever its end, whether or not the extension gave anything, on the Trigger's tick: keep
it quick. A request dropped while its guard runs (a "Run now", a dry-run) kills the guard and ends
it `failed`.

The guard runs in its own process group, and the daemon kills that group whole as the guard ends:
on a timeout, on a dropped request, and also when a guard exits on its own but leaves a process in
the background. What the guard started dies with it, the token
along. A process that leaves the group (`setsid`, a daemon that detaches) escapes this.

Without an extension answering, the guard runs exactly as before: the daemon's environment and
`PDO_TARGET_REPO`.

## Events

`on_event` and `/ws` carry the same JSON. After every authorized and successful mutation, an
`operation_applied`:

```json
{ "type": "operation_applied", "actor": { "kind": "local_operator" },
  "operation": { "resource": "project", "verb": "update", "target": "p1", "projects": ["p1"] },
  "entity": { "kind": "project", "id": "p1" } }
```

The Operation names its Projets: a Trigger's creation and each of its edits name the Projet the
Trigger launches its Runs in (an edit moving it names the one it leaves, then the one it joins), so
an extension learns of a Trigger in its Projet without asking.

An extension's own events arrive as `{"type": "extension_event", "extension", "name", "payload"}`.
Who opens and leaves a Run arrives as `presence_arrived` and `presence_left` (0.12,
[Presences](#presences-012)).

**The Run events** arrive as `{"type": "event", "event": {"run_id", "kind", "ts", "node_id",
"iter", "payload"}}`. Those of a Review comment (0.14) carry the Actor of the gesture:

| `kind` | `payload` |
| --- | --- |
| `review_comment_sent` | the comment: `id`, `repo`, `path`, `side`, `line`, `from_ref`, `to_ref`, `text`, `excerpt`, `author`, `actor`, `sent_at`, `batch_id` |
| `review_comment_replied` | `id`, `author`, `actor`, `text`, `proposes_resolution` |
| `review_comment_resolved`, `review_comment_reopened` | `id`, `by`, `actor` |
| `review_comment_delivery` | `ids`, `state` (`awaiting`, `blocked`, `exited`), `reason`; `actor` on a « Send again » |

`author` and `by` name the role: `user` for a person, `manager` or a node id for an agent (read
from the session the call came from, even when an extension identified its caller). `actor` is
the Actor of the request: the person an extension identified, or the one an agent's session acts
for; `{"kind": "local_operator"}` without such an extension. An event recorded before 0.14 has no
`actor`. `GET /runs/<id>/review/comments` lists the comments with the same `actor`, plus
`resolved_by_actor`, `reopened_by_actor` and each reply's `actor`.

`repo` names the repository the comment is anchored in: the alias of a writable secondary of the
Run, absent for the primary (every comment written before the Review covered several
repositories). The Review's reads take the same `repo` query: `GET /runs/<id>/review/repos` lists
the repositories it covers (the primary, then each writable secondary, with `files` and
`comments`, and the read-only ones under `read_only`); `GET /runs/<id>/refs`,
`/runs/<id>/diff/structured`, `/runs/<id>/file` and `/runs/<id>/review/comments` read the
repository `?repo=<alias>` names (`404` for a read-only or unknown one); a comment sent with
`repo` is anchored there.

The archive of a Run and its teardown (the copies, then the removal of its folders, which go on
after the archive answered) send these, which an extension reads to warn the Administrateurs when
the disk of a Run is not reclaimed:

| `kind` | `payload` |
| --- | --- |
| `run_archived` | the Run left the list (one event per Run of a cascade, children first); `heads`, by repository (its path, or the URL of a secondary), the commit the Run ended on there; no payload when it had none |
| `run_archive_incomplete` | its teardown could not keep or remove everything: `cause` (in words), `left_on_disk` (the absolute folders it left, its run folder first, so that nothing is lost), `bytes_left` (their size when it was found, absent before it was measured) |
| `run_secret_given` | a person gave the Run a secret: `name`, never the value, and `actor`. The Run's `secrets` lists those `given` (`name`, `given_at`, `given_by`) and the names `erased` when it ended |
| `run_teardown_done` | after a `run_archive_incomplete`, a teardown that left nothing on the disk: the Archivage incomplet is over; no payload |

The Run stays `archived` throughout. A daemon that meets the same cause again at boot sends nothing
new; a Retry (`{"kind": "retry_teardown"}` on `POST /runs/<id>/commands`, `pdo run retry-teardown`,
asked as the archive's Operation `cleanup_run`) always ends in one of the last two. `GET /runs/<id>`
and the rows of `GET /runs` carry the current one as `archive_incomplete` (`cause`, `left_on_disk`,
`bytes_left`, `at`). The `cause` of a folder it could not remove ends with ` on <folder>`, the
folder whose rights stopped it (the one to fix before a Retry). The header
`X-Archive-Incomplete-Count` of `GET /runs` counts the Runs **the query keeps** that carry one,
before the page, like `X-Total-Count`: an archived Run being out of the default list, read it on
`GET /runs?archived=only` (or `archived=include`) to count them all.

**Guard what a Reader may not read (0.11).** An event about an entity of a Projet goes, by
default, to every `/ws` connection. Attach the read that protects it, and the core sends it only to
the connections whose Actor may run that read (a Reader of another Projet receives nothing of it):

```rust
let read = Operation::new(ResourceKind::extension("notes", "note"), Verb::Read)
    .on(&note.id)
    .in_projects([note.project.clone()]);
host.publish(ExtensionEvent::new("note_changed", payload).guarded_by(read));
```

The core asks `authorize` once per connection and per read (the answer kept 5 s, as for a Run),
and sends the event without the guard: the envelope does not change. A guard that is no read
refuses every connection. Without an extension that restricts the reads, every connection
receives it. An `operation_applied` on an extension's Ressource needs no guard: the core guards it
with the read of its entity, in the Projets of its Operation, so fill those Projets when you build
the Operation, and its `entity` for a creation (without either, the message reaches every
connection). Your own `authorize` then answers that read: refuse it where the Actor may not read
the entity. For a deletion, the entity is gone when the read is asked: decide on the Projets of
the Operation, not by looking the entity up, or no connection learns of the deletion.
