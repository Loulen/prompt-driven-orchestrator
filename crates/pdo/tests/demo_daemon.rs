//! The demo daemon of the Feature Paths (#930): `pdo daemon`, plus the test
//! extension. Ignored by the suite, it serves until killed:
//!
//! ```sh
//! PDO_DEMO_PORT=6280 PDO_DEMO_ROOT=/path/to/state PDO_TEST_EXTENSION_REFUSE=project:update \
//!   cargo test -p pdo-daemon --test it demo_daemon -- --ignored --nocapture
//! ```
//!
//! - `PDO_DEMO_PORT`: the port, `6280` by default.
//! - `PDO_BIND`: the address it listens on, `127.0.0.1` by default. A sandboxed
//!   Run needs `0.0.0.0`: its container calls the daemon through the host gateway.
//! - `PDO_DEMO_ROOT`: the directory the daemon keeps its state under, like the
//!   working directory of `pdo daemon`; the current one by default. Pipelines
//!   are read from `$PDO_DEMO_ROOT/.pdo/pipelines`, not from `$HOME`.
//! - `PDO_TEST_EXTENSION_REFUSE`: what the test extension refuses (`none`, `all`,
//!   `panic`, or rules `<resource>:<verb>[#<place>][@<project>][~<actor>]`
//!   separated by `,`, a bare `@` meaning « in no Projet », `#machine` or
//!   `#container` where the terminal runs), `project:update` by default. `POST /ext/test/refusal {"refuse": …}`
//!   changes it while the daemon runs (CORE-5: `run:read@<p2>` hides the Runs
//!   of a Projet, `repository:read` the loupe, `run:create@<p2>` the Projet in
//!   the New Run form).
//! - `PDO_TEST_EXTENSION_TOKEN`: the token the test extension requires
//!   (`test_extension/gate.rs`); unset, it admits every request. The CLI sends
//!   it as `PDO_TOKEN`, the browser signs in on `/ext/test/sign-in`; its holder
//!   is the identified Actor `alice`, shown « Alice ». `PUT /ext/test/gate
//!   {"token": …, "redirect": …}` switches it while the daemon runs.
//! - `PDO_TEST_EXTENSION_REDIRECT`: `1` redirects a refused request to the
//!   sign-in page (the UI follows it) instead of a bare `401`.
//! - `PDO_TEST_EXTENSION_INCOMPATIBLE`: `1` starts with the UI bundle declaring
//!   a React major the front does not run (`POST /ext/test/incompatible` switches
//!   it while the daemon runs).
//! - `PDO_TEST2_NO_ICON`: `1` has the second test extension (`test2`) declare
//!   no icon of its own: its sections show the letter « S ».
//! - `PDO_TEST_INTEROP`: `1` also loads the three interop peers `a`, `b`, `c`
//!   (`test_extension/interop.rs`), which mutate their items through the Host:
//!   `POST /ext/a/items {"name": …}` creates one, `GET /ext/a/items` lists
//!   them, `POST /ext/b/refusal {"refuses": true}` has `b` refuse every
//!   Operation on an extension's resource.
//! - `PDO_DEMO_HOSTED`: which of the hosted-location test extensions
//!   (`test_extension/hosted.rs`) to add after the test extension: `a,b` (A
//!   hosts `a/panneau`, B contributes), `a` (B removed), none by default.
//! - `PDO_DEMO_B_PANELS`: how many sections B contributes to `a/panneau`, `1`
//!   by default (`POST /ext/b/panels {"count": n}` switches it while the
//!   daemon runs). Its ids are the interop peers': not with `PDO_TEST_INTEROP`.
//! - `PDO_PUBLIC_URL`: the environment tier of the Public URL, read as by
//!   `pdo daemon` (`pdo ext test public-url` answers it while no setting is
//!   stored).
//!
//! - `PDO_TEST_NODE_ENV`: the variables the test extension adds to every Node
//!   (API 0.8), `NAME=value` pairs separated by commas (`FIXTURE_HELLO=monde`);
//!   none by default (`PUT /ext/test/launch {"env": {…}}` switches them).
//! - `PDO_TEST_NODE_PREAMBLE`: the text it puts at the top of every agent's
//!   preamble (`Ligne de fixture`); none by default (`PUT /ext/test/launch
//!   {"preamble": …}`).
//! - `PDO_DEMO_RUNNER`: a directory; set, the test extension provides its
//!   Runner `test-runner` (API 0.41, `test_extension/runners.rs`) and every
//!   Run whose repository has an `origin`, or that has no repository, is
//!   assigned to it: `pdo runner` in a child process, cloning under
//!   `<dir>/runner-root`, with the demo daemon's `HOME` (its harness logins).
//!   A relaunch after a loss goes to the embedded Runner, or to a second provided Runner `test-runner-b`
//!   with `PDO_DEMO_RUNNERS=2` (same as `PDO_DEMO_RUNNER_RELAUNCH=test-runner-b`).
//!   A Run set aside comes back on the Runner it left, or on the one `PUT
//!   /ext/test/runners/resume {"to": "test-runner-b"}` names.
//!   Its tmux servers listen under `<dir>/tmux` (its `TMUX_TMPDIR`), never
//!   beside the user's.
//!   Kill the child (`pgrep -f runner_child`) to lose it:
//!   its tmux sessions go with it (its machine gone), unless
//!   `PDO_DEMO_RUNNER_RELAUNCH=same` starts it again, which stops them.
//!   `POST /ext/test/runners/test-runner/cut {"cut": true}` cuts its link
//!   (frames dropped both ways, the link kept open), `{"cut": false}`
//!   restores it. `POST /ext/test/runners/test-runner/presume-lost` declares
//!   it lost while its process, its sessions and its clones live on (a
//!   provider's watchdog misjudging it, CORE-501): its nodes turn
//!   Interrupted, the process links again at the next Run assigned to it, or
//!   when `POST /ext/test/runners/place-freed` has the core reach it again
//!   (CORE-502).
//! - `PDO_DEMO_RUNNER_RELAUNCH`: `same` sends a relaunch after a loss (Retry,
//!   Restart, `pdo node recover`) back to `test-runner` instead of the
//!   embedded Runner; any other Runner id (`test-runner-b`) to that second
//!   Runner, a `pdo runner` process of its own cloning under
//!   `<dir>/runner-root/<id>` (CORE-502); with `PDO_DEMO_RUNNER` only.
//! - `PDO_DEMO_RUNNER_HARNESS_PATH`: the harness `PATH` of `test-runner`
//!   (its `PDO_HARNESS_PROBE_PATH`), where its `pdo runner` finds and probes
//!   its harnesses, apart from the daemon's (the demo daemon's own is
//!   `PDO_HARNESS_PROBE_PATH`); `PDO_DEMO_RUNNER_HARNESS_PROBE_MS` how often
//!   it probes them again (`--harness-probe-ms`, 10 minutes by default; also
//!   before each node). `GET /ext/test/harness-versions` reads the versions of
//!   the daemon's machine and of each Runner (`Host::harness_versions`).
//!   `PDO_DEMO_RUNNER_REVISION`: the protocol revision its `Welcome` says, an
//!   older `pdo runner` (below 10: it declares no harness version); with
//!   `PDO_DEMO_RUNNER` only.
//! - `PDO_DEMO_RUNNER_RELINK`: `signal` has the provider signal a Runner
//!   presumed lost whose process links again (`Host::runner_place_freed`, as
//!   a real provider does): freeze its process (`SIGSTOP`), presume it lost,
//!   thaw it (`SIGCONT`), and the core gets it back without a gesture
//!   (CORE-502).
//!   Unset, every Run stays on the embedded Runner.
//!   Set or not (API 0.46), `PUT /ext/test/runners {"answer": "wait"}` has
//!   every new Run wait for a Runner, `{"answer": "refuse", "reason": …,
//!   "remedy": …}` refuses it, `{"answer": "runner"}` goes back to the above;
//!   `POST /ext/test/runners/place-freed` signals that a place freed, and the
//!   waiting Runs are asked again, oldest first. `GET
//!   /ext/test/runners/requests` lists every Affectation asked, with the
//!   harness of the Run (`harness`), whether it waited and its relaunch.
//!   `PUT /ext/test/runners/clone {"delay_ms": 10000, "fail": "fatal: …"|null}`
//!   has the Runner's next clones wait, then fail with those words of git
//!   when `fail` is given (CORE-441: a Run en préparation, its failed clone);
//!   `{"delay_ms": 0}` puts them back.
//! - `PDO_TEST_RUNNER_ANSWER`: what the provider answers when the daemon
//!   starts (`wait`, `refuse`, `runner` by default), so a restart keeps every
//!   Runner full; `PDO_TEST_RUNNER_REASON` / `PDO_TEST_RUNNER_REMEDY` word a
//!   refusal. `PUT /ext/test/runners` changes it afterwards.
//! - `PDO_TEST_SANDBOX_FLOOR`: `sandboxed` has the test extension impose the
//!   Sandbox on the embedded Runner from its start (`Host::impose_sandbox`);
//!   `PUT /ext/test/sandbox-floor {"floor": "sandboxed"|null}` poses and lifts
//!   it while the daemon runs. `GET /settings` › `sandbox_floor` reads it.
//! - The Capacité of its Runners (`RunnerProvider::capacity`): none at start
//!   (the status bar shows the sessions); `PUT /ext/test/runners/capacity`
//!   with `{"busy", "places", "waiting", "lost", "link"?, "waiting_note"?,
//!   "runners"?: [{"name", "state", "tone", "busy", "places"}]}` gives one and
//!   signals it (`Host::runner_capacity_changed`), `null` takes it back. Set or
//!   not, with or without `PDO_DEMO_RUNNER`.
//! - Why a waiting Run waits (`RunnerProvider::wait_reason`): nothing at
//!   start; `PUT /ext/test/runners/wait-reason` with `{"reason", "remedy"?,
//!   "link"?}` has `POST /runs` and `pdo run create` give it for every Run
//!   that waits from then on, `{"panic": true}` plays a provider that panics,
//!   `null` takes it back. The Run's page says it too, a `"link_label"` naming
//!   the button of its link.
//! - No Sandbox (`RunnerProvider::no_sandbox`): `PUT /ext/test/runners/no-sandbox
//!   {"why": "no Runner here gives one"}` has the core refuse the Runs that ask
//!   for a Sandbox, New Run say it under its Sandbox; `{"why": null}` takes it back.
//! - The mark of its Settings page (`counter` on `settings/page`): `PUT
//!   /ext/test/attention {"count": 1, "detail": "…"}`, `{"count": 0}` takes it back.
//!
//! Its Destinations de bug report (API 0.28): « Test inbox » (accepts the
//! prompts) and « Test board »; a report sent there is readable at `GET
//! /ext/test/bug-reports/<n>` (the link of its toast), `PUT
//! /ext/test/bug-reports/refusal {"reason": …}` has the next ones refused.
//!
//! Its Sessions hébergées (API 0.19): `POST /ext/test/sessions {"key", "kind":
//! "agent", "folder"?: {"kind": "project_repo"}|{"kind": "repository_copy",
//! "repository"?, "branch"?}|{"kind": "empty"}|{"kind": "path", "path"}|
//! {"kind": "home"}, "project"?, "config"?: {"harness", "model",
//! "effort", "prompt"}}` opens one on behalf of the caller, `GET
//! /ext/test/sessions[/<key>]` reads them, `DELETE /ext/test/sessions/<key>`
//! terminates one, `POST /ext/test/sessions/<key>/relaunch` relaunches an
//! ended one, `PUT /ext/test/sessions/<key>/config {"harness", "model",
//! "effort", "prompt"}` configures its next relaunch, `PUT
//! /ext/test/sessions/<key>/zoom {"zoom"}` sets its Zoom du terminal, `POST
//! /ext/test/sessions/<key>/type {"text"}` lays a text in its input without
//! Enter, `POST /ext/test/sessions/<key>/forget` forgets an ended one, `GET
//! /ext/test/sessions/<key>/live[/<path>]` lists and reads its Artefacts live,
//! `GET /ext/test/session-folders` says why no folder of the machine may be
//! chosen. The test page at `#/ext/test/topbar/end/hosted` opens them with a
//! form (key, Projet, where it works, prompt) and lists them; `…/hosted/<key>`
//! (`…/hosted/agent`: the agent `demo-agent`, opened on the first visit) shows
//! the terminal of one and its detail (the core's bricks: header, gestures, tabs, Artefacts live, Zoom du
//! terminal, information, configuration, journal), the same for every
//! browser; `test2` adds a tab to that detail (`session/detail`). The test
//! page's icon counts the live sessions the caller started (`GET
//! /ext/test/counter`), in the accent while one waits. The detail drives the
//! session by its id: `GET /sessions/<id>/hosted`, `POST …/terminate`, `POST
//! …/relaunch`, `PUT …/config`, `GET …/events`, `GET …/live[/<path>]`.
//! Each is a Run of one agent (`run_id`); a hosted session's `pdo`
//! acts as who opened it (`pdo wait-user` declares its wait, `pdo complete`
//! is refused).
//!
//! It suspends a Trigger on `PUT /ext/test/suspensions {"trigger_id", "reason"}`
//! and lifts it on `DELETE /ext/test/suspensions/<id>`.
//!
//! It gives an Actor's network git operations (clone by URL, New Run's fetch,
//! a Source de skills, a Trigger's fetch) variables on `PUT /ext/test/git-env
//! {"actor": "alice", "env": {"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0":
//! "credential.helper", "GIT_CONFIG_VALUE_0": "<helper script>", …}, "label":
//! "…"}` (the id of an identified Actor, else `local_operator`; an empty `env`
//! removes them); `GET /ext/test/git-env` lists the names given and the
//! operations asked about.
//!
//! The test extension keeps its data under `$HOME/.pdo/extensions/test/`: give
//! the demo daemon a disposable `HOME`.
//!
//! With `--exact`, the filter is the full path `demo_daemon::demo_daemon`.
//!
//! The caller named by the `x-pdo-test-actor` header is the identified Actor.
//!
//! It plays the `fixture` of the core's Feature Paths (CORE-3): it declares the
//! Ressource `test/note` (`GET /resources` lists it after the core's, and the
//! interop peers' `<id>/item` with `PDO_TEST_INTEROP=1`), and
//! `GET /ext/test/operations` lists every Operation it was asked about, with
//! its actor and its Projets (`operation.projects`).
//!
//! A second test extension (`test2`) is registered after it: it adds a section
//! to `project/edit`, so that location shows two extensions' sections, one to
//! `run/new`, and a tab to `session/detail`. It has no page and declares its
//! own icon, `/ext/test2/icon.svg`, which its sections show
//! (`PDO_TEST2_NO_ICON=1`: it declares none, they show the letter « S »).
//!
//! Its command line answers `PDO_DAEMON_URL=http://127.0.0.1:<port> pdo ext test
//! echo salut` (stdout `salut`, stderr the Actor it sees), and its skill
//! `test-extension-cli` is in the Banque de skills, in the « Test extension »
//! folder.

use std::net::{IpAddr, Ipv4Addr};

use crate::test_extension::hosted::{ContributorB, HostA};
use crate::test_extension::interop::Peer;
use crate::test_extension::runners::{Answer, RunnerSetup, RUNNER};
use crate::test_extension::{Refusal, SecondTestExtension, TestExtension};

/// The address of `PDO_BIND`. Loopback without it, unlike `pdo daemon`: a demo
/// opens to the network only when asked.
fn demo_bind(text: Option<&str>) -> IpAddr {
    text.map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |text| {
        text.parse().expect("PDO_BIND is an IP address")
    })
}

#[test]
fn the_demo_daemon_listens_where_it_is_asked_and_on_loopback_otherwise() {
    assert_eq!(demo_bind(Some("0.0.0.0")), Ipv4Addr::UNSPECIFIED);
    assert_eq!(demo_bind(None), Ipv4Addr::LOCALHOST);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "serves until killed: the demo daemon of the Feature Paths"]
async fn demo_daemon() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .try_init();

    let port: u16 = std::env::var("PDO_DEMO_PORT")
        .ok()
        .map(|p| p.parse().expect("PDO_DEMO_PORT is a port"))
        .unwrap_or(6280);
    if let Ok(root) = std::env::var("PDO_DEMO_ROOT") {
        std::fs::create_dir_all(&root).unwrap();
        std::env::set_current_dir(&root).unwrap();
    }
    let refusal = std::env::var("PDO_TEST_EXTENSION_REFUSE")
        .map(|text| Refusal::parse(&text).unwrap())
        .unwrap_or_else(|_| Refusal::parse("project:update").unwrap());

    let bind = demo_bind(std::env::var("PDO_BIND").ok().as_deref());
    // This process is the test binary: a container that mounted it as its `pdo`
    // could not run `pdo complete`.
    let config = pdo::Config::from_cli(Some(bind), port)
        .unwrap()
        .with_sandbox_pdo_bin(env!("CARGO_BIN_EXE_pdo"));
    let (ext, control) = TestExtension::new(refusal.clone());
    control.set_gate(crate::test_extension::gate::Gate::from_env());
    control
        .set_incompatible(std::env::var("PDO_TEST_EXTENSION_INCOMPATIBLE").as_deref() == Ok("1"));
    if let Ok(vars) = std::env::var("PDO_TEST_NODE_ENV") {
        control.launch.set_env(
            vars.split(',')
                .filter_map(|pair| pair.split_once('='))
                .map(|(k, v)| (k.trim().to_string(), v.to_string()))
                .collect(),
        );
    }
    if let Ok(text) = std::env::var("PDO_TEST_NODE_PREAMBLE") {
        control.launch.set_preamble(Some(text));
    }
    if let Ok(dir) = std::env::var("PDO_DEMO_RUNNER") {
        let mut setup = RunnerSetup::under(std::path::Path::new(&dir));
        if let Some(home) = std::env::var_os("HOME") {
            setup.home = home.into();
        }
        match std::env::var("PDO_DEMO_RUNNER_RELAUNCH").as_deref() {
            Ok("same") => setup.relaunch_to = Some(RUNNER.to_string()),
            Ok("") | Ok("embedded") | Err(_) => {}
            Ok(other) => setup.relaunch_to = Some(other.to_string()),
        }
        if std::env::var("PDO_DEMO_RUNNERS").as_deref() == Ok("2") {
            setup.relaunch_to = Some("test-runner-b".to_string());
        }
        // A Runner killed that no relaunch starts again takes its machine,
        // and so its sessions, with it; one a relaunch starts again stops
        // them itself, as inherited (ADR-0133).
        setup.exit_stops_its_sessions = setup.relaunch_to.as_deref() != Some(RUNNER);
        // Its harnesses: those on this `PATH`, probed this often; an older
        // Runner says its revision (below 10, it declares no version).
        if let Ok(path) = std::env::var("PDO_DEMO_RUNNER_HARNESS_PATH") {
            setup.env.push(("PDO_HARNESS_PROBE_PATH".into(), path));
        }
        if let Ok(ms) = std::env::var("PDO_DEMO_RUNNER_HARNESS_PROBE_MS") {
            setup.args.extend(["--harness-probe-ms".to_string(), ms]);
        }
        if let Ok(revision) = std::env::var("PDO_DEMO_RUNNER_REVISION") {
            let revision = revision
                .parse()
                .expect("PDO_DEMO_RUNNER_REVISION is a number");
            setup.says_revision = Some(revision);
        }
        match std::env::var("PDO_DEMO_RUNNER_RELINK").as_deref() {
            Ok("signal") => setup.relink_signals = true,
            Ok("") | Err(_) => {}
            Ok(other) => panic!("PDO_DEMO_RUNNER_RELINK: `{other}` (signal)"),
        }
        control.runners.enable(setup);
    }
    if let Ok(name) = std::env::var("PDO_TEST_RUNNER_ANSWER") {
        let reason = std::env::var("PDO_TEST_RUNNER_REASON").ok();
        let remedy = std::env::var("PDO_TEST_RUNNER_REMEDY").ok();
        control.runners.answer(Answer::named(
            name.trim(),
            reason.as_deref(),
            remedy.as_deref(),
        ));
    }
    let mut extensions = ext.boxed();
    extensions.push(Box::new(
        if std::env::var("PDO_TEST2_NO_ICON").as_deref() == Ok("1") {
            SecondTestExtension::without_icon()
        } else {
            SecondTestExtension::default()
        },
    ));
    let hosted = std::env::var("PDO_DEMO_HOSTED").unwrap_or_default();
    let interop = std::env::var("PDO_TEST_INTEROP").as_deref() == Ok("1");
    assert!(
        !(interop && !hosted.trim().is_empty()),
        "PDO_TEST_INTEROP and PDO_DEMO_HOSTED both load extensions `a` and `b`: pick one"
    );
    for id in hosted.split(',').map(str::trim).filter(|id| !id.is_empty()) {
        match id {
            "a" => extensions.push(Box::new(HostA)),
            "b" => {
                let (b, panels) = ContributorB::new();
                if let Ok(count) = std::env::var("PDO_DEMO_B_PANELS") {
                    panels.set_panels(count.parse().expect("PDO_DEMO_B_PANELS is a number"));
                }
                extensions.push(Box::new(b));
            }
            other => panic!("PDO_DEMO_HOSTED: unknown extension `{other}` (a, b)"),
        }
    }
    if interop {
        extensions.extend(Peer::trio().0);
    }
    let daemon = pdo::serve(config, extensions).await.unwrap();
    eprintln!(
        "demo daemon listening on http://{} (test extension refusing {refusal:?})",
        daemon.addr()
    );
    daemon.wait().await.unwrap();
}
