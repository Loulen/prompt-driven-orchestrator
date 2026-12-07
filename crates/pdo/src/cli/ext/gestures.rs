//! (The Marketplace's gestures, `source …`, `available` and `install <id>`, are
//! in `market.rs`.)
//!
//! `pdo ext install --file <path>`, `pdo ext list`, `pdo ext contract`,
//! `pdo ext remove <id> [--yes]` and `pdo ext restart <id>`: the gestures on the instance's extensions, the CLI
//! twin of Settings › Extensions › Installed. Each takes `--json` and prints
//! what the daemon answers; without it, one line per extension, or one
//! sentence.
//!
//! Exit codes: `0` done; `1` refused or unreachable, the reason on stderr (an
//! actor who may not do it is told so, as everywhere).

use std::process::ExitCode;

use reqwest::StatusCode;
use serde_json::Value;

use super::Daemon;

const GESTURES: &[&str] = &[
    "contract",
    "install",
    "list",
    "remove",
    "restart",
    "source",
    "available",
    "update",
    "purge",
];

/// Whether `word` names one of the gestures rather than an extension.
pub(super) fn is_gesture(word: &str) -> bool {
    GESTURES.contains(&word)
}

/// What the arguments after the gesture say.
#[derive(Debug, PartialEq, Eq)]
struct Arguments {
    json: bool,
    yes: bool,
    file: Option<String>,
    id: Option<String>,
}

fn parse(args: &[String]) -> Result<Arguments, String> {
    let mut parsed = Arguments {
        json: false,
        yes: false,
        file: None,
        id: None,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => parsed.json = true,
            "--yes" => parsed.yes = true,
            "--file" => {
                parsed.file = Some(args.next().ok_or("`--file` needs a path")?.clone());
            }
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other if parsed.id.is_none() => parsed.id = Some(other.to_string()),
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    Ok(parsed)
}

pub(super) fn run(daemon: &Daemon, gesture: &str, args: &[String]) -> ExitCode {
    if super::market::handles(gesture, args) {
        return super::market::run(daemon, gesture, args);
    }
    let args = match parse(args) {
        Ok(args) => args,
        Err(why) => {
            eprintln!("Error: {why}. Usage: pdo ext install --file <path> | list | contract | remove <id> [--yes] | restart <id> [--json]");
            return ExitCode::FAILURE;
        }
    };
    match gesture {
        "contract" => contract(daemon, &args),
        "list" => list(daemon, &args),
        "install" => match &args.file {
            Some(file) => install(daemon, &args, file),
            None => usage("`pdo ext install` needs `--file <path>`: a folder holding an executable named `extension`, or the executable"),
        },
        "remove" => match &args.id {
            Some(id) => remove(daemon, &args, id),
            None => usage("`pdo ext remove` needs the id of an installed extension"),
        },
        "restart" => match &args.id {
            Some(id) => restart(daemon, &args, id),
            None => usage("`pdo ext restart` needs the id of an installed extension"),
        },
        _ => unreachable!("only the gestures reach here"),
    }
}

fn usage(why: &str) -> ExitCode {
    eprintln!("Error: {why}.");
    ExitCode::FAILURE
}

fn contract(daemon: &Daemon, args: &Arguments) -> ExitCode {
    match call(
        daemon,
        daemon
            .client
            .get(format!("{}/installed-extensions/contract", daemon.url())),
    ) {
        Ok((_, body)) => {
            if args.json {
                println!("{body}");
            } else {
                let contract = body["contract"].as_str().unwrap_or("?");
                let oldest = body["oldest_major"].as_u64();
                let current = contract
                    .split('.')
                    .next()
                    .and_then(|m| m.parse::<u64>().ok());
                let runs = match (oldest, current) {
                    (Some(o), Some(c)) if o == c => format!("major {o} only"),
                    (Some(o), Some(c)) => format!("majors {o} to {c}"),
                    _ => "the accepted majors".to_string(),
                };
                println!("Extension API {contract} (runs extensions built for {runs})");
            }
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

fn list(daemon: &Daemon, args: &Arguments) -> ExitCode {
    match call(
        daemon,
        daemon
            .client
            .get(format!("{}/installed-extensions", daemon.url())),
    ) {
        Ok((_, body)) => {
            if args.json {
                println!("{body}");
            } else {
                for extension in body.as_array().into_iter().flatten() {
                    println!("{}", line(extension));
                }
            }
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

fn install(daemon: &Daemon, args: &Arguments, file: &str) -> ExitCode {
    // The daemon reads the path on its own machine: make it absolute here.
    let path = std::path::absolute(file).unwrap_or_else(|_| file.into());
    let request = daemon
        .client
        .post(format!("{}/installed-extensions", daemon.url()))
        .json(&serde_json::json!({ "path": path }));
    match call(daemon, request) {
        Ok((_, body)) => done(args, &body, &format!("{} is installed.", describe(&body))),
        Err(code) => code,
    }
}

fn remove(daemon: &Daemon, args: &Arguments, id: &str) -> ExitCode {
    let confirmed = if args.yes { "?confirmed=true" } else { "" };
    let request = daemon.client.delete(format!(
        "{}/installed-extensions/{id}{confirmed}",
        daemon.url()
    ));
    match call(daemon, request) {
        Ok(_) => done(
            args,
            &serde_json::json!({ "id": id, "removed": true }),
            &format!("{id} is removed. Its data is kept."),
        ),
        Err(code) => code,
    }
}

fn restart(daemon: &Daemon, args: &Arguments, id: &str) -> ExitCode {
    let request = daemon.client.post(format!(
        "{}/installed-extensions/{id}/restart",
        daemon.url()
    ));
    match call(daemon, request) {
        Ok((_, body)) => done(args, &body, &format!("{} is restarted.", describe(&body))),
        Err(code) => code,
    }
}

fn done(args: &Arguments, body: &Value, sentence: &str) -> ExitCode {
    if args.json {
        println!("{body}");
    } else {
        println!("{sentence}");
    }
    ExitCode::SUCCESS
}

/// `name version`, as the daemon named the extension.
fn describe(extension: &Value) -> String {
    format!(
        "{} {}",
        extension["name"].as_str().unwrap_or("The extension"),
        extension["version"].as_str().unwrap_or_default()
    )
    .trim()
    .to_string()
}

/// One extension on one line: id, kind, version, state, source.
fn line(extension: &Value) -> String {
    let field = |name: &str| extension[name].as_str().unwrap_or("-").to_string();
    let mut state = field("state");
    if let (Some(attempt), Some(max)) = (
        extension["restart"]["attempt"].as_u64(),
        extension["restart"]["max"].as_u64(),
    ) {
        state = match state.as_str() {
            "restarting" => format!("restarting ({attempt} of {max})"),
            "failed" => format!("failed (stopped after {attempt} crashes)"),
            _ => state,
        };
    }
    let mut line = format!(
        "{}\t{}\t{}\t{}\t{}",
        field("id"),
        field("kind"),
        field("version"),
        state,
        field("source")
    );
    if let Some(detail) = extension["detail"].as_str() {
        line.push_str(&format!("\t{detail}"));
    }
    line
}

/// Send `request`; the answer's body when it succeeded, else the reason on
/// stderr and the code to exit with.
pub(super) fn call(
    daemon: &Daemon,
    request: reqwest::blocking::RequestBuilder,
) -> Result<(StatusCode, Value), ExitCode> {
    call_as(daemon, request, false)
}

/// [`call`] for a gesture run with `--json`: a refusal the daemon names
/// (`error`) is printed as it came, on stdout, so a script tells the refusals
/// apart by their `error` instead of reading text. Without `json`, [`call`].
pub(super) fn call_as(
    daemon: &Daemon,
    request: reqwest::blocking::RequestBuilder,
    json: bool,
) -> Result<(StatusCode, Value), ExitCode> {
    let response = daemon
        .identified(request)
        .send()
        .map_err(|e| daemon.unreachable(e))?;
    let status = response.status();
    let body: Value = response.json().unwrap_or(Value::Null);
    if status.is_success() {
        return Ok((status, body));
    }
    match refusal(status, &body, json) {
        Refused::Json(body) => println!("{body}"),
        Refused::Text(reason) => eprintln!("Error: {reason}"),
    }
    Err(ExitCode::FAILURE)
}

/// A refusal the CLI makes itself, before asking the daemon anything, printed
/// as a refusal of the daemon would be: with `--json`, `{"error", "message"}`
/// on stdout; else the sentence on stderr.
pub(super) fn refuse(error: &str, message: &str, json: bool) -> ExitCode {
    let body = serde_json::json!({ "error": error, "message": message });
    match refusal(StatusCode::UNPROCESSABLE_ENTITY, &body, json) {
        Refused::Json(body) => println!("{body}"),
        Refused::Text(reason) => eprintln!("Error: {reason}"),
    }
    ExitCode::FAILURE
}

/// How a refusal of the daemon is printed.
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    /// On stdout, the daemon's body as it came.
    Json(Value),
    /// On stderr, after `Error: `.
    Text(String),
}

fn refusal(status: StatusCode, body: &Value, json: bool) -> Refused {
    if json && body["error"].is_string() {
        return Refused::Json(body.clone());
    }
    let mut reason = match pdo_extension_api::Denied::from_body(body) {
        Some(denied) => denied.for_an_agent(),
        None => body["message"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("the daemon answered {status}")),
    };
    if body["error"] == "consequences_to_confirm" {
        reason.push_str(" Run it again with `--yes` to confirm.");
    }
    Refused::Text(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_gestures_are_the_reserved_words() {
        for word in [
            "contract",
            "install",
            "list",
            "remove",
            "restart",
            "source",
            "available",
            "update",
            "purge",
        ] {
            assert!(is_gesture(word));
        }
        assert!(!is_gesture("test"));
    }

    #[test]
    fn the_arguments_are_read_in_any_order() {
        assert_eq!(
            parse(&args(&["--file", "/x", "--json"])).unwrap(),
            Arguments {
                json: true,
                yes: false,
                file: Some("/x".into()),
                id: None
            }
        );
        assert_eq!(
            parse(&args(&["demo", "--json"])).unwrap(),
            Arguments {
                json: true,
                yes: false,
                file: None,
                id: Some("demo".into())
            }
        );
    }

    #[test]
    fn a_stray_option_or_argument_is_refused() {
        assert!(parse(&args(&["--nope"])).is_err());
        assert!(parse(&args(&["a", "b"])).is_err());
        assert!(parse(&args(&["--file"])).is_err());
    }

    #[test]
    fn a_refusal_in_json_is_the_daemon_s_body_and_in_text_its_message() {
        let body = serde_json::json!({"error": "invalid_extension", "message": "the executable adds more"});
        let status = StatusCode::UNPROCESSABLE_ENTITY;
        assert_eq!(refusal(status, &body, true), Refused::Json(body.clone()));
        assert_eq!(
            refusal(status, &body, false),
            Refused::Text("the executable adds more".to_string())
        );
        // A body the daemon did not name stays a text, even with `--json`.
        assert_eq!(
            refusal(status, &Value::Null, true),
            Refused::Text("the daemon answered 422 Unprocessable Entity".to_string())
        );
    }
}
