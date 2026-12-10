//! `pdo run create` (#721, ADR-0064): the thin CLI client of the daemon's
//! `POST /runs`. Blocking `reqwest`, no tokio runtime; `0`/`1` exit mapping,
//! and `5` for a Run the Runner provider refused ([`run_create_exit`]).

use std::time::Duration;

use anyhow::{Context, Result};
use pdo_kernel::actor::{SESSION_NODE_HEADER, SESSION_RUN_HEADER};
use pdo_platform::adapters::cli::daemon::{bank_skill_ref, skill_bank, Daemon};

use super::run_action::RunAction;
use super::upload::{
    intermediary_refusal_detail, run_create_multipart, upload_timeout, upload_transport_error,
};
use super::{cli_daemon_url, session_env_claim};
use crate::application::run_queue::{refusal_text, REFUSED_LEAD};

/// Parse a JSON-typed flag. The error names the flag, so an agent reading the
/// stderr knows which argument was malformed.
fn parse_json_arg(flag: &str, raw: &str) -> Result<serde_json::Value> {
    serde_json::from_str(raw).with_context(|| format!("invalid JSON for --{flag}: {raw}"))
}

/// `--skills`: comma-separated ids or names of the bank (`a,b`), or a JSON
/// list of `{id, name}` objects sent as is. Each key becomes the `{id, name}`
/// of the skill it names in the bank `read_bank` gives (read only for one key
/// at least), the wire shape of the Run tier's `SkillRef` list (#668: identity
/// is the id, the name its label). A key the bank does not know passes as is.
pub(crate) fn parse_skills_arg(
    raw: &str,
    read_bank: impl FnOnce() -> Result<serde_json::Value>,
) -> Result<serde_json::Value> {
    let trimmed = raw.trim();
    if trimmed.starts_with('[') {
        return parse_json_arg("skills", trimmed);
    }
    let keys: Vec<&str> = trimmed
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if keys.is_empty() {
        return Ok(serde_json::json!([]));
    }
    let bank = read_bank()?;
    let refs: Vec<serde_json::Value> = keys
        .into_iter()
        .map(|key| bank_skill_ref(&bank, key, None))
        .collect();
    Ok(serde_json::json!(refs))
}

/// `--ext <id>.<key>=<value>` (repeatable): the `extensions` object of `POST
/// /runs`, `{"<id>": {"<key>": "<value>", …}, …}`. The value is a string, split
/// at the first `=` only (it may hold `=` and `.`); the id at the first `.`.
/// The same key given twice is refused rather than one silently dropped.
pub(crate) fn parse_ext_args(raw: &[String]) -> Result<serde_json::Value> {
    let mut extensions = serde_json::Map::new();
    for arg in raw {
        let malformed = || anyhow::anyhow!("invalid --ext {arg}: expected <id>.<key>=<value>");
        let (path, value) = arg.split_once('=').ok_or_else(malformed)?;
        let (id, key) = path.split_once('.').ok_or_else(malformed)?;
        let (id, key) = (id.trim(), key.trim());
        if id.is_empty() || key.is_empty() {
            return Err(malformed());
        }
        let entry = extensions
            .entry(id.to_string())
            .or_insert_with(|| serde_json::json!({}));
        let object = entry.as_object_mut().expect("built as an object");
        if object.contains_key(key) {
            anyhow::bail!("--ext {id}.{key} given twice");
        }
        object.insert(key.to_string(), serde_json::json!(value));
    }
    Ok(serde_json::Value::Object(extensions))
}

/// `--env NAME=VALUE` (repeatable): the `env` array of `POST /runs`, each a
/// plain variable. A reserved or malformed name fails here, before the daemon.
pub(crate) fn parse_env_args(raw: &[String]) -> Result<serde_json::Value> {
    let vars = raw
        .iter()
        .map(|arg| {
            pdo_workspace::domain::declared_env::parse_assignment(arg)
                .map_err(|e| anyhow::anyhow!("invalid --env {arg}: {e}"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(serde_json::json!(vars))
}

/// Exit code of `pdo run create` when the Runner provider refused the Run
/// (API 0.46): no Run exists, no branch is left.
pub const EXIT_RUN_REFUSED: u8 = 5;

/// A creation the Runner provider refused (`code: run_refused`): why, and
/// what to do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRefused {
    pub reason: String,
    pub remedy: Option<String>,
}

impl RunRefused {
    /// The refusal a `POST /runs` answer carries, if it is one.
    fn from_body(raw: &str) -> Option<Self> {
        let body: serde_json::Value = serde_json::from_str(raw).ok()?;
        if body["code"] != crate::application::run_queue::RUN_REFUSED {
            return None;
        }
        let refusal = &body["refusal"];
        Some(Self {
            // Without its reason, the daemon's sentence, its lead taken off.
            reason: match refusal["reason"].as_str() {
                Some(reason) => reason.to_string(),
                None => {
                    let error = body["error"].as_str()?;
                    error
                        .strip_prefix(REFUSED_LEAD)
                        .unwrap_or(error)
                        .to_string()
                }
            },
            remedy: refusal["remedy"].as_str().map(str::to_string),
        })
    }
}

/// The sentence of the `409`, word for word: its lead, its reason, its remedy.
impl std::fmt::Display for RunRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{REFUSED_LEAD}{}",
            refusal_text(&self.reason, self.remedy.as_deref())
        )
    }
}

impl std::error::Error for RunRefused {}

/// The exit code of `pdo run create`: `0`, `5` for a refused Run (its reason
/// and remedy on stderr), `1` for any other failure.
pub fn run_create_exit(result: Result<()>) -> std::process::ExitCode {
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => match e.downcast_ref::<RunRefused>() {
            Some(refused) => {
                eprintln!("error: {refused}");
                std::process::ExitCode::from(EXIT_RUN_REFUSED)
            }
            None => {
                eprintln!("Error: {e:?}");
                std::process::ExitCode::FAILURE
            }
        },
    }
}

/// The flag a refusal naming the Projets of the repository asks for (its
/// `projects`, a repository in several of them and none named): ` Pass
/// --project <id>: <name> (<id>), …`. `None` for any other refusal.
fn project_hint(raw: &str) -> Option<String> {
    let body: serde_json::Value = serde_json::from_str(raw).ok()?;
    let projects = body.get("projects")?.as_array()?;
    let named: Vec<String> = projects
        .iter()
        .filter_map(|p| Some(format!("{} ({})", p["name"].as_str()?, p["id"].as_str()?)))
        .collect();
    if named.is_empty() {
        return Some(" Pass --project <id>.".to_string());
    }
    Some(format!(" Pass --project <id>: {}.", named.join(", ")))
}

/// One-shot `pdo run create` (issue #721, ADR-0064): the thin CLI client of the
/// daemon's `POST /runs`. Like the other one-shots, blocking `reqwest` and no
/// tokio runtime (see `crates/pdo/src/entry.rs`); `Result` → `0`/`1` exit mapping, `5` for a
/// refused Run ([`run_create_exit`]).
///
/// The body is built field by field rather than by serialising a struct, so the
/// pass-through stays visibly in lock-step with the daemon's
/// `CREATE_RUN_FIELDS` — and provenance never enters it: identity travels in
/// the session headers, exactly like the UI's fetch calls.
pub fn run_run_create(action: RunAction) -> Result<()> {
    let RunAction::Create {
        pipeline,
        input,
        input_file,
        image,
        file,
        variables,
        skills,
        agent_choice,
        harness,
        sandbox,
        target_repo,
        project,
        no_repo,
        target_repos,
        source_branch,
        name,
        auto_name,
        auto_fail,
        provisioning,
        env,
        ext,
        wait_prepared,
    } = action
    else {
        anyhow::bail!("`pdo run create` only: `wait` and `list` have their own entry points");
    };

    let url = cli_daemon_url();

    // #779: `--input-file` reads the prompt from disk (clap already refuses it
    // together with `--input`). Read eagerly so a missing file fails before
    // the daemon is even reached.
    let input = match input_file {
        Some(path) => std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read --input-file {}", path.display()))?,
        None => input,
    };

    let mut body = serde_json::Map::new();
    body.insert("pipeline".into(), serde_json::json!(pipeline));
    body.insert("input".into(), serde_json::json!(input));
    if let Some(v) = variables {
        body.insert("variables".into(), parse_json_arg("variables", &v)?);
    }

    if let Some(v) = skills {
        let read_bank = || skill_bank(&Daemon::from_env());
        body.insert("skills".into(), parse_skills_arg(&v, read_bank)?);
    }
    if let Some(v) = agent_choice {
        body.insert("agent_choice".into(), parse_json_arg("agent-choice", &v)?);
    }
    if let Some(v) = harness {
        // No validation here (ADR-0045) — the daemon refuses an unknown one at
        // spawn, naming it.
        body.insert("harness".into(), serde_json::json!(v));
    }
    if let Some(v) = sandbox {
        body.insert("sandbox".into(), serde_json::json!(v));
    }
    if let Some(v) = target_repo {
        body.insert("target_repo".into(), serde_json::json!(v));
    }
    if let Some(v) = project {
        body.insert("project_id".into(), serde_json::json!(v));
    }
    if no_repo {
        body.insert("no_repo".into(), serde_json::json!(true));
    }
    if let Some(v) = target_repos {
        body.insert("target_repos".into(), parse_json_arg("target-repos", &v)?);
    }
    if let Some(v) = source_branch {
        body.insert("source_branch".into(), serde_json::json!(v));
    }
    if let Some(v) = name {
        body.insert("name".into(), serde_json::json!(v));
    }
    if let Some(v) = auto_name {
        body.insert("auto_name".into(), serde_json::json!(v));
    }
    if let Some(v) = auto_fail {
        body.insert("auto_fail".into(), serde_json::json!(v));
    }
    if let Some(v) = provisioning {
        body.insert("provisioning".into(), parse_json_arg("provisioning", &v)?);
    }
    if !env.is_empty() {
        body.insert("env".into(), parse_env_args(&env)?);
    }
    if !ext.is_empty() {
        body.insert("extensions".into(), parse_ext_args(&ext)?);
    }

    let session = session_env_claim();
    // #779: any `--image` / `--file` switches the body to multipart — the same
    // text fields as the JSON shape (non-scalars as JSON strings, like the UI),
    // plus one `images` / `files` part per attachment. Files are read here so a
    // missing path is named locally, before any request.
    let (form, attachment_bytes) = if image.is_empty() && file.is_empty() {
        (None, 0)
    } else {
        let (form, bytes) = run_create_multipart(&body, &image, &file)?;
        (Some(form), bytes)
    };
    // #839: a bounded wait. Without it a stalled upload hangs the command
    // forever; with it a slow link still gets a budget that grows with the
    // payload, and the failure names what was being sent and to whom.
    let timeout = upload_timeout(attachment_bytes);
    let client = reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .build()
        .context("failed to build the HTTP client")?
        .post(format!("{url}/runs"));
    let mut req = match form {
        Some(form) => client.multipart(form),
        None => client.json(&body),
    };
    if let Some((run_id, node_id)) = &session {
        req = req
            .header(SESSION_RUN_HEADER, run_id)
            .header(SESSION_NODE_HEADER, node_id);
    }
    let resp = req
        .send()
        .map_err(|e| upload_transport_error(&url, attachment_bytes, timeout, &e))?;

    let status = resp.status();
    let raw = resp.text().unwrap_or_default();
    if !status.is_success() {
        // Readable: surface the daemon's own `error` sentence when there is one
        // (unknown pipeline, refused session claim, …). A body that is not the
        // daemon's JSON came from something in front of it (#839): say so, and
        // for a 413 name the proxy body limit rather than PDO's own budget.
        // An admission refusal (401) says `sign in first` in its `message`.
        let detail = super::run_list::daemon_sentence(&raw).unwrap_or_else(|| {
            intermediary_refusal_detail(&url, status.as_u16(), attachment_bytes, &raw)
        });
        // API 0.46: the Runner provider refused the Run, which was not
        // created: its reason and its remedy, and the exit code `5`.
        if let Some(refused) = RunRefused::from_body(&raw) {
            return Err(refused.into());
        }
        let hint = project_hint(&raw).unwrap_or_default();
        anyhow::bail!("daemon refused run creation ({status}): {detail}{hint}");
    }
    let parsed: serde_json::Value = serde_json::from_str(&raw)
        .with_context(|| format!("unreadable success body from daemon: {raw}"))?;
    let run_id = parsed
        .get("run_id")
        .and_then(|v| v.as_str())
        .with_context(|| format!("`run_id` missing from daemon response: {raw}"))?
        .to_string();

    println!("{}", created_lines(&run_id, session.as_ref(), &parsed));
    if wait_prepared && parsed.get("preparation").is_some_and(|p| !p.is_null()) {
        return super::run_create_wait::wait_for_preparation(&url, &run_id);
    }
    Ok(())
}

/// What `pdo run create` prints of the Run it created: its id, whether it
/// waits for a Runner and where in line (API 0.46), whose child it is. A
/// waiting Run says on a second line that nothing of it has started.
fn created_lines(
    run_id: &str,
    session: Option<&(String, String)>,
    created: &serde_json::Value,
) -> String {
    let rank = created.get("queue_rank").and_then(|v| v.as_u64());
    let preparation = &created["preparation"];
    let preparing_on = preparation["runner_name"].as_str();
    let state = match (rank, preparing_on) {
        (Some(rank), _) => format!("created, waiting for a Runner · {} in line", ordinal(rank)),
        (None, Some(runner)) => format!(
            "created, preparing on {runner} · {}",
            preparation["phase"].as_str().unwrap_or("cloning")
        ),
        (None, None) => "created".to_string(),
    };
    let origin = match session {
        Some((parent_run, parent_node)) => {
            format!(" — child of run {parent_run} (node {parent_node})")
        }
        None => " (root run)".to_string(),
    };
    let mut lines = format!("Run {run_id} {state}{origin}.");
    if rank.is_some() {
        lines.push_str(&wait_reason_lines(&created["waiting"]));
        lines.push_str(
            "\nNothing has started yet: it starts by itself, in order of creation, when a Runner that can carry it has a free place.",
        );
    } else if preparing_on.is_some() {
        lines.push_str(
            "\nIts first node starts once its Runner has cloned it; a failed clone fails the Run with its cause (`pdo run status`).",
        );
    }
    lines
}

/// Why a created Run waits, when its Runner provider said it: the reason,
/// then the remedy and its link, each on a line of its own.
fn wait_reason_lines(waiting: &serde_json::Value) -> String {
    let Some(reason) = waiting["reason"].as_str() else {
        return String::new();
    };
    let mut lines = format!("\nWhy: {}.", reason.trim_end_matches('.'));
    if let Some(remedy) = waiting["remedy"].as_str() {
        lines.push_str(&format!("\nTo wait less: {remedy}"));
    }
    if let Some(link) = waiting["link"].as_str() {
        lines.push_str(&format!("\nOpen: {link}"));
    }
    lines
}

/// `1st`, `2nd`, `3rd`, `4th`, … `11th`, `12th`, `13th`, `21st`, …
fn ordinal(n: u64) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_created_run_that_waits_says_so_on_its_created_line() {
        let waiting = created_lines(
            "r",
            None,
            &serde_json::json!({"run_id": "r", "queue_rank": 2}),
        );
        let mut lines = waiting.lines();
        assert_eq!(
            lines.next(),
            Some("Run r created, waiting for a Runner · 2nd in line (root run).")
        );
        assert!(
            lines
                .next()
                .is_some_and(|l| l.starts_with("Nothing has started yet")),
            "{waiting}"
        );
        let parent = ("p".to_string(), "n".to_string());
        assert_eq!(
            created_lines(
                "r",
                Some(&parent),
                &serde_json::json!({"run_id": "r", "queue_rank": 1})
            )
            .lines()
            .next(),
            Some("Run r created, waiting for a Runner · 1st in line — child of run p (node n).")
        );
        assert_eq!(
            created_lines(
                "r",
                None,
                &serde_json::json!({"run_id": "r", "queue_rank": 1, "waiting": {
                    "reason": "Only one Runner carries it.",
                    "remedy": "Save a token in your Profile.",
                    "link": "https://pdo/#/profile"
                }})
            )
            .lines()
            .skip(1)
            .take(3)
            .collect::<Vec<_>>(),
            [
                "Why: Only one Runner carries it.",
                "To wait less: Save a token in your Profile.",
                "Open: https://pdo/#/profile"
            ]
        );
        assert_eq!(
            created_lines("r", None, &serde_json::json!({"run_id": "r"})),
            "Run r created (root run)."
        );
        assert_eq!(
            created_lines("r", Some(&parent), &serde_json::json!({"run_id": "r"})),
            "Run r created — child of run p (node n)."
        );
    }

    #[test]
    fn a_created_run_in_preparation_names_its_runner_and_its_phase() {
        let created = serde_json::json!({
            "run_id": "r",
            "preparation": {"runner": "r1", "runner_name": "Box 1", "phase": "cloning"},
        });
        let lines = created_lines("r", None, &created);
        let mut lines = lines.lines();
        assert_eq!(
            lines.next(),
            Some("Run r created, preparing on Box 1 · cloning (root run).")
        );
        assert!(lines
            .next()
            .is_some_and(|l| l.starts_with("Its first node starts once its Runner has cloned it")));
    }

    #[test]
    fn ordinals_read_as_english() {
        let read: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 101, 111]
            .into_iter()
            .map(ordinal)
            .collect();
        assert_eq!(
            read,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "101st",
                "111th"
            ]
        );
    }

    #[test]
    fn a_refused_run_reads_its_reason_and_its_remedy() {
        let raw = r#"{"error":"The Run is refused: this harness is on no Runner. Install it.",
            "code":"run_refused",
            "refusal":{"code":"no_runner","reason":"this harness is on no Runner.","remedy":"Install it."}}"#;
        let refused = RunRefused::from_body(raw).expect("a refusal");
        assert_eq!(
            refused.to_string(),
            "The Run is refused: this harness is on no Runner. Install it."
        );
        assert_eq!(
            RunRefused::from_body(r#"{"error":"unknown pipeline"}"#),
            None
        );
        // Without its reason, the sentence is not led twice.
        let bare = RunRefused::from_body(
            r#"{"error":"The Run is refused: no Runner.","code":"run_refused"}"#,
        )
        .expect("a refusal");
        assert_eq!(bare.to_string(), "The Run is refused: no Runner.");
        assert_eq!(
            run_create_exit(Err(refused.into())),
            std::process::ExitCode::from(EXIT_RUN_REFUSED)
        );
    }

    #[test]
    fn a_refusal_naming_the_projets_of_the_repository_asks_for_one() {
        let raw = r#"{"error":"This repository is in Alpha and Beta: pick its Project.",
            "projects":[{"id":"p1","name":"Alpha"},{"id":"p2","name":"Beta"}]}"#;
        assert_eq!(
            project_hint(raw).as_deref(),
            Some(" Pass --project <id>: Alpha (p1), Beta (p2).")
        );
        assert_eq!(
            project_hint(r#"{"error":"x","projects":[]}"#).as_deref(),
            Some(" Pass --project <id>.")
        );
        assert_eq!(project_hint(r#"{"error":"unknown project `p`"}"#), None);
        assert_eq!(project_hint("<html>"), None);
    }

    #[test]
    fn run_create_skills_arg_accepts_ids_names_and_json() {
        // Comma-separated ids or names become the wire shape of the Run
        // tier's SkillRef list: the bank's id, labelled by its name (#668).
        let bank = || {
            Ok(serde_json::json!({ "skills": [
                { "id": "ext-test-alpha", "name": "alpha" },
                { "id": "beta", "name": "beta" },
            ]}))
        };
        let parsed = parse_skills_arg("alpha, beta ,,ext-test-alpha,gamma", bank).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!([
                { "id": "ext-test-alpha", "name": "alpha" },
                { "id": "beta", "name": "beta" },
                { "id": "ext-test-alpha", "name": "alpha" },
                { "id": "gamma", "name": "gamma" },
            ])
        );
        // A JSON list passes through verbatim — `{id, name}` labels survive,
        // and the bank is not read, nor for no key at all.
        let unread = || -> Result<serde_json::Value> { panic!("bank read") };
        let parsed = parse_skills_arg(r#"[{"id":"a","name":"A"}]"#, unread).unwrap();
        assert_eq!(parsed, serde_json::json!([{ "id": "a", "name": "A" }]));
        assert_eq!(
            parse_skills_arg(" , ", unread).unwrap(),
            serde_json::json!([])
        );
        assert!(parse_skills_arg("[broken", unread).is_err());
    }

    #[test]
    fn env_flags_fill_the_run_layer() {
        let parsed = parse_env_args(&["GREETING=run".into(), "URL=a=b".into()]).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!([
                {"name": "GREETING", "value": "run", "secret": false},
                {"name": "URL", "value": "a=b", "secret": false},
            ])
        );
        let err = parse_env_args(&["PDO_RUN_ID=x".into()]).unwrap_err();
        assert!(err.to_string().contains("reserved"), "{err}");
        assert!(parse_env_args(&["NOVALUE".into()]).is_err());
    }

    #[test]
    fn ext_flags_fill_the_extensions_object() {
        let raw: Vec<String> = ["test.cle=valeur", "test.autre=a=b.c", "test2.x="]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            parse_ext_args(&raw).unwrap(),
            serde_json::json!({
                "test": { "cle": "valeur", "autre": "a=b.c" },
                "test2": { "x": "" },
            })
        );
        for bad in ["test", "test=v", ".k=v", "test.=v"] {
            let err = parse_ext_args(&[bad.to_string()]).unwrap_err().to_string();
            assert!(err.contains("expected <id>.<key>=<value>"), "{bad}: {err}");
        }
        let twice = parse_ext_args(&["t.k=1".into(), "t.k=2".into()]).unwrap_err();
        assert_eq!(twice.to_string(), "--ext t.k given twice");
    }
}
