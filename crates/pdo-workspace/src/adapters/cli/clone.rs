//! `pdo project member add <id> <URL>`: the daemon clones the repository into
//! its clones folder and the Projet receives it. The command starts the
//! clone, follows it to its end over `/repos/clones*` and says how it ended;
//! Ctrl+C cancels it.
//!
//! The URL is never printed as typed, it may carry a token: the daemon's is,
//! its credentials dropped.

use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use pdo_platform::adapters::cli::daemon::{segment, Answer, Daemon, NotFound};
use serde_json::{json, Value};

use super::interrupt::Interrupt;
use super::render::member_done;
use crate::domain::clone::is_remote_url;
use crate::domain::remote::shown_remote;

/// How often a running clone is read, as the interface does.
const EVERY: Duration = Duration::from_millis(500);
/// How long the daemon may miss every read before the command gives up: the
/// clone goes on without it.
const GIVE_UP_AFTER: Duration = Duration::from_secs(30);

/// Whether `text` is for the clone route rather than a path: a URL the daemon
/// clones, or one it refuses by name (`ftp://…`).
pub(super) fn names_a_url(text: &str) -> bool {
    text.contains("://") || is_remote_url(text)
}

/// How a clone ended.
#[derive(Debug, PartialEq, Eq)]
enum Ending {
    Done,
    Cancelled,
    /// Carries the daemon's sentence.
    Failed(String),
}

/// How `job` ended; `None` while it runs.
fn ending(job: &Value) -> Option<Ending> {
    match job["state"].as_str() {
        Some("running") => None,
        Some("done") => Some(Ending::Done),
        Some("cancelled") => Some(Ending::Cancelled),
        _ => Some(Ending::Failed(
            job["error"]
                .as_str()
                .unwrap_or("the clone failed")
                .to_string(),
        )),
    }
}

pub(super) fn add_by_url(daemon: &Daemon, id: &str, url: &str, json: bool) -> Result<()> {
    let id = id.trim();
    // Listening first: a Ctrl+C while the clone starts is not lost.
    let interrupt = Interrupt::listen();
    let job = start(daemon, id, url)?;
    let path = job["path"].as_str().unwrap_or_default().to_string();
    let reused = job["reused"] == true;
    if !reused {
        eprintln!("Cloning {} into {path}", job["url"].as_str().unwrap_or(""));
    }
    match follow(daemon, job, &interrupt)? {
        Ending::Done => {}
        Ending::Failed(cause) => bail!("{cause}"),
        Ending::Cancelled if interrupt.asked() => {
            if reused {
                eprintln!("Cancelled: nothing was added");
            } else {
                eprintln!("Clone cancelled: nothing was kept, nothing was added");
            }
            interrupt.end_as_interrupted()
        }
        Ending::Cancelled => bail!("the clone was cancelled"),
    }
    if reused {
        eprintln!("Already cloned in {path}: reused");
    }
    let project = joined(daemon.get(&format!("/projects/{}", segment(id))), id, &path)?;
    member_done(&project, &path, "added", json);
    Ok(())
}

/// The clone of `url` for the Projet `id`, as it starts.
fn start(daemon: &Daemon, id: &str, url: &str) -> Result<Value> {
    let no_such_project = || NotFound("no such project".to_string());
    // The route reads a blank Projet as none, and would clone for nobody.
    if id.is_empty() {
        return Err(no_such_project().into());
    }
    let body = json!({ "url": url, "project_id": id });
    let answer = daemon.post("/repos/clones", Some(&body))?;
    // Without a body, and only ever about the Projet.
    if answer.status.as_u16() == 404 {
        return Err(no_such_project().into());
    }
    answer
        .ok()
        // A refusal may quote the URL it was given, credentials included.
        .map_err(|e| anyhow!(e.to_string().replace(url.trim(), &shown_remote(url))))?
        .json()
}

/// Follow `job` to its end, cancelling it once `interrupt` is asked.
fn follow(daemon: &Daemon, mut job: Value, interrupt: &Interrupt) -> Result<Ending> {
    let id = segment(job["id"].as_str().unwrap_or_default());
    let mut progress = Progress::new();
    let mut misses = Misses::default();
    let mut cancelled = false;
    loop {
        if let Some(ending) = ending(&job) {
            return Ok(ending);
        }
        progress.show(&job);
        // Once the cancel is answered, the clone is still read to its end:
        // the daemon may answer before what was written is removed.
        let cancelling = !cancelled && interrupt.asked();
        let answer = if cancelling {
            daemon.delete(&format!("/repos/clones/{id}"), None)
        } else {
            daemon.get(&format!("/repos/clones/{id}"))
        };
        match read(answer)? {
            Some(read) => {
                cancelled |= cancelling;
                misses = Misses::default();
                job = read;
            }
            None if misses.too_long(Instant::now()) => bail!(
                "the daemon has not answered for {} s: the clone into {} may still be running. \
                 The same command follows it again",
                GIVE_UP_AFTER.as_secs(),
                job["path"].as_str().unwrap_or_default()
            ),
            None => {}
        }
        if ending(&job).is_none() {
            pause(|| !cancelled && interrupt.asked() && !misses.any());
        }
    }
}

/// The clone an answer carries; `None` for a read the daemon missed (out of
/// reach, or failing), which ends nothing: the clone goes on without it.
fn read(answer: Result<Answer>) -> Result<Option<Value>> {
    let Ok(answer) = answer else {
        return Ok(None);
    };
    match answer.status.as_u16() {
        404 => bail!(
            "the daemon no longer knows this clone: it restarted, or the clone was dismissed. \
             Run the same command again"
        ),
        500..=599 => Ok(None),
        // An answer cut before its body reads as `null`.
        _ => Ok(Some(answer.ok()?.json()?).filter(|job| !job.is_null())),
    }
}

/// Wait before the next read, or until `woken`.
fn pause(woken: impl Fn() -> bool) {
    let until = Instant::now() + EVERY;
    while Instant::now() < until && !woken() {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The reads missed in a row.
#[derive(Default)]
struct Misses {
    since: Option<Instant>,
}

impl Misses {
    fn any(&self) -> bool {
        self.since.is_some()
    }

    /// One more, at `now`: whether they have lasted too long.
    fn too_long(&mut self, now: Instant) -> bool {
        now.duration_since(*self.since.get_or_insert(now)) >= GIVE_UP_AFTER
    }
}

/// The Projet the clone at `path` joined, from the answer that reads it. A
/// clone is done even when it could not join: its Projet was deleted while it
/// ran, or the store failed.
fn joined(answer: Result<Answer>, id: &str, path: &str) -> Result<Value> {
    let unread = || format!("the clone is in {path}, but the Project {id} cannot be read");
    let answer = answer.with_context(unread)?;
    if answer.status.as_u16() == 404 {
        bail!("the clone is in {path}, but it joined no Project: {id} no longer exists");
    }
    let project = answer.ok().and_then(|a| a.json()).with_context(unread)?;
    let member = project["members"]
        .as_array()
        .is_some_and(|members| members.iter().any(|m| m == path));
    if !member {
        bail!(
            "the clone is in {path}, but it joined no Project: \
             `pdo project member add {id} {path}` adds it"
        );
    }
    Ok(project)
}

/// The progress of a clone, rewritten on one line of a terminal; nothing
/// elsewhere (a log, an agent).
struct Progress {
    terminal: bool,
    shown: bool,
}

impl Progress {
    fn new() -> Self {
        Self {
            terminal: std::io::stderr().is_terminal(),
            shown: false,
        }
    }

    fn show(&mut self, job: &Value) {
        if !self.terminal {
            return;
        }
        if let Some(line) = progress_line(&job["progress"]) {
            eprint!("\r\x1b[K{line}");
            let _ = std::io::stderr().flush();
            self.shown = true;
        }
    }
}

/// The line is cleared: what follows starts its own.
impl Drop for Progress {
    fn drop(&mut self) {
        if self.shown {
            eprint!("\r\x1b[K");
        }
    }
}

/// `Receiving objects: 64%, 38.20 MiB`; `None` before git says anything.
fn progress_line(progress: &Value) -> Option<String> {
    let mut line = progress["phase"].as_str()?.to_string();
    if let Some(percent) = progress["percent"].as_u64() {
        line.push_str(&format!(": {percent}%"));
    }
    if let Some(size) = progress["size"].as_str() {
        line.push_str(&format!(", {size}"));
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, body: &str) -> Result<Answer> {
        Ok(Answer {
            status: axum::http::StatusCode::from_u16(status).unwrap(),
            bytes: body.as_bytes().to_vec(),
        })
    }

    #[test]
    fn a_url_is_told_from_a_path() {
        for url in [
            "https://h/a/b.git",
            "ssh://git@h/a",
            "file:///srv/a",
            "git@host:a/b",
            "ftp://h/x",
        ] {
            assert!(names_a_url(url), "{url}");
        }
        for path in ["/srv/a", ".", "../a", "./a@b:c", "github.com/a/b"] {
            assert!(!names_a_url(path), "{path}");
        }
    }

    #[test]
    fn a_clone_ends_done_cancelled_or_failed_with_its_cause() {
        let ended = |state: &str| ending(&json!({ "state": state, "error": null }));
        assert_eq!(ended("running"), None);
        assert_eq!(ended("done"), Some(Ending::Done));
        assert_eq!(ended("cancelled"), Some(Ending::Cancelled));
        assert_eq!(
            ending(&json!({ "state": "failed", "error": "No repository answers at x" })),
            Some(Ending::Failed("No repository answers at x".into()))
        );
        assert_eq!(
            ended("failed"),
            Some(Ending::Failed("the clone failed".into()))
        );
    }

    #[test]
    fn a_clone_done_without_its_projet_is_a_failure_that_names_the_clone() {
        let body = r#"{ "members": ["/srv/web", "/clones/app"] }"#;
        let project = joined(answer(200, body), "p", "/clones/app").unwrap();
        assert_eq!(project["members"][1], "/clones/app");

        for (got, why) in [
            (answer(200, r#"{ "members": ["/srv/web"] }"#), "no Project"),
            (answer(404, "no such project"), "no longer exists"),
            (answer(500, ""), "cannot be read"),
            (Err(anyhow!("cut")), "cannot be read"),
        ] {
            let err = joined(got, "p", "/clones/app").unwrap_err();
            let said = format!("{err:?}");
            assert!(said.contains("the clone is in /clones/app"), "{said}");
            assert!(said.contains(why), "{said}");
            assert!(err.downcast_ref::<NotFound>().is_none(), "exit 1: {said}");
        }
    }

    #[test]
    fn a_missed_read_ends_nothing_and_an_unknown_clone_does() {
        for missed in [
            Err(anyhow!("cut")),
            answer(503, "restarting"),
            answer(200, ""),
        ] {
            assert_eq!(read(missed).unwrap(), None);
        }
        let job = read(answer(200, r#"{"state":"running"}"#)).unwrap();
        assert_eq!(job, Some(json!({ "state": "running" })));
        let gone = read(answer(404, "")).unwrap_err();
        assert!(gone.to_string().contains("no longer knows"), "{gone}");
        assert!(gone.downcast_ref::<NotFound>().is_none(), "exit 1");
        assert!(read(answer(403, r#"{"error":"no"}"#)).is_err());
    }

    #[test]
    fn the_reads_missed_in_a_row_give_up_after_a_while() {
        let start = Instant::now();
        let mut misses = Misses::default();
        assert!(!misses.any());
        assert!(!misses.too_long(start));
        assert!(misses.any());
        assert!(!misses.too_long(start + GIVE_UP_AFTER / 2));
        assert!(misses.too_long(start + GIVE_UP_AFTER));
    }

    #[test]
    fn the_progress_reads_as_one_line() {
        assert_eq!(progress_line(&Value::Null), None);
        assert_eq!(
            progress_line(
                &json!({ "phase": "Receiving objects", "percent": 64, "size": "38.20 MiB" })
            )
            .as_deref(),
            Some("Receiving objects: 64%, 38.20 MiB")
        );
        assert_eq!(
            progress_line(&json!({ "phase": "Resolving deltas", "percent": 3, "size": null }))
                .as_deref(),
            Some("Resolving deltas: 3%")
        );
    }
}
