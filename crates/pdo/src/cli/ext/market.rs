//! The Marketplace from the command line, the twin of the Marketplace screen
//! and of Settings › Extensions › Sources:
//!
//! - `pdo ext source add <owner/name | https address of an index> [--token-stdin | --token <t>]`,
//!   `source list`, `source remove <source>`, `source refresh [<source>]`,
//!   `source token <source> (--token-stdin | --token <t>)`;
//! - `pdo ext available`: what the Sources publish;
//! - `pdo ext install <id> [--source <source>] [--version <v>]
//!   --accept-capabilities`: the explicit flag is the confirmation the screen
//!   asks for (the version gestures, `update` and `purge`, are in `versions.rs`).
//!
//! Each takes `--json` and prints what the daemon answers (the same data as the
//! screen); without it, one line per item. A token is best given on standard
//! input: an argument shows in the process list.

use std::io::Read;
use std::process::ExitCode;

use serde_json::Value;

use super::choice::{choose_version, listing_line, pick, version_of};
use super::gestures::{call, call_as};
use super::Daemon;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Arguments {
    pub(super) json: bool,
    pub(super) token: Option<String>,
    pub(super) token_stdin: bool,
    pub(super) source: Option<String>,
    pub(super) version: Option<String>,
    pub(super) accept: bool,
    pub(super) yes: bool,
    pub(super) words: Vec<String>,
}

pub(super) fn parse(args: &[String]) -> Result<Arguments, String> {
    let mut parsed = Arguments::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("`{name}` needs a value"))
        };
        match arg.as_str() {
            "--json" => parsed.json = true,
            "--token-stdin" => parsed.token_stdin = true,
            "--accept-capabilities" => parsed.accept = true,
            "--yes" => parsed.yes = true,
            "--token" => parsed.token = Some(value("--token")?),
            "--source" => parsed.source = Some(value("--source")?),
            "--version" => parsed.version = Some(value("--version")?),
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => parsed.words.push(other.to_string()),
        }
    }
    Ok(parsed)
}

/// Whether `pdo ext <gesture> <args…>` is a gesture of the Marketplace: the
/// Sources, the list of what is available, or an install by id (without
/// `--file`).
pub(super) fn handles(gesture: &str, args: &[String]) -> bool {
    match gesture {
        "source" | "available" | "update" | "purge" => true,
        "install" => !args.iter().any(|a| a == "--file"),
        _ => false,
    }
}

const USAGE: &str = "Usage: pdo ext source add <owner/name|https-address> [--token-stdin] | list | remove <source> | refresh [<source>] | token <source> --token-stdin; pdo ext available; pdo ext install <id> [--source <source>] [--version <v>] --accept-capabilities; pdo ext update <id> [--source <source>] [--version <v>] [--yes]; pdo ext purge <id> [--yes] [--json]";

pub(super) fn run(daemon: &Daemon, gesture: &str, args: &[String]) -> ExitCode {
    let (sub, rest) = match (gesture, args.split_first()) {
        ("source", Some((sub, rest))) => (sub.as_str(), rest),
        ("source", None) => {
            return usage("`pdo ext source` needs `add`, `list`, `remove`, `refresh` or `token`")
        }
        (other, _) => (other, args),
    };
    let args = match parse(rest) {
        Ok(args) => args,
        Err(why) => return usage(&why),
    };
    match (gesture, sub) {
        ("source", "add") => source_add(daemon, &args),
        ("source", "list") => source_list(daemon, &args),
        ("source", "remove") => source_remove(daemon, &args),
        ("source", "refresh") => source_refresh(daemon, &args),
        ("source", "token") => source_token(daemon, &args),
        ("source", other) => usage(&format!("unknown `pdo ext source {other}`")),
        ("available", _) => available(daemon, &args),
        ("install", _) => install(daemon, &args),
        ("update", _) => super::versions::update(daemon, &args),
        ("purge", _) => super::versions::purge(daemon, &args),
        _ => unreachable!("only the gestures of the Marketplace reach here"),
    }
}

pub(super) fn usage(why: &str) -> ExitCode {
    eprintln!("Error: {why}. {USAGE}");
    ExitCode::FAILURE
}

fn source<'a>(args: &'a Arguments, what: &str) -> Result<&'a str, ExitCode> {
    match args.words.as_slice() {
        [repo] => Ok(repo),
        _ => Err(usage(&format!(
            "{what} needs one Source: `owner/name` or the https address of an index"
        ))),
    }
}

/// The address of a Source's endpoint: the Source is ONE percent-encoded path
/// segment (an address holds slashes), then `tail`.
fn source_endpoint(daemon: &Daemon, source: &str, tail: &[&str]) -> String {
    let mut url = reqwest::Url::parse(daemon.url()).expect("the daemon's address is an address");
    if let Ok(mut segments) = url.path_segments_mut() {
        segments
            .pop_if_empty()
            .push("extension-sources")
            .push(source)
            .extend(tail);
    }
    url.to_string()
}

/// The token the arguments give: standard input, or `--token`.
fn token(args: &Arguments) -> Result<Option<String>, ExitCode> {
    if args.token_stdin {
        let mut text = String::new();
        if std::io::stdin().read_to_string(&mut text).is_err() {
            return Err(usage("the token could not be read from standard input"));
        }
        let text = text.trim().to_string();
        return if text.is_empty() {
            Err(usage("standard input holds no token"))
        } else {
            Ok(Some(text))
        };
    }
    Ok(args.token.clone())
}

pub(super) fn print(
    args: &Arguments,
    body: &Value,
    lines: impl FnOnce() -> Vec<String>,
) -> ExitCode {
    if args.json {
        println!("{body}");
    } else {
        for line in lines() {
            println!("{line}");
        }
    }
    ExitCode::SUCCESS
}

fn source_line(source: &Value) -> String {
    let field = |name: &str| source[name].as_str().unwrap_or("-").to_string();
    let repo = if source["default"] == Value::Bool(true) {
        format!("{} (default)", field("repo"))
    } else {
        field("repo")
    };
    let mut line = format!(
        "{}\t{}\t{} extension(s)\t{}",
        repo,
        field("access"),
        source["extension_count"].as_u64().unwrap_or(0),
        field("last_read_at")
    );
    if let Some(error) = source["error"].as_str() {
        line.push_str(&format!("\terror: {error}"));
    }
    line
}

fn source_add(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let repo = match source(args, "`pdo ext source add`") {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    let token = match token(args) {
        Ok(token) => token,
        Err(code) => return code,
    };
    let request = daemon
        .client
        .post(format!("{}/extension-sources", daemon.url()))
        .json(&serde_json::json!({ "repo": repo, "token": token }));
    match call(daemon, request) {
        Ok((_, body)) => print(args, &body, || vec![source_line(&body)]),
        Err(code) => code,
    }
}

fn source_list(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let request = daemon
        .client
        .get(format!("{}/extension-sources", daemon.url()));
    match call(daemon, request) {
        Ok((_, body)) => print(args, &body, || {
            body.as_array()
                .into_iter()
                .flatten()
                .map(source_line)
                .collect()
        }),
        Err(code) => code,
    }
}

fn source_remove(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let repo = match source(args, "`pdo ext source remove`") {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    let request = daemon.client.delete(source_endpoint(daemon, repo, &[]));
    match call(daemon, request) {
        Ok(_) => {
            print(
                args,
                &serde_json::json!({ "repo": repo, "removed": true }),
                || {
                    vec![format!("{repo} is removed. Its installed extensions keep running, without a Source.")]
                },
            )
        }
        Err(code) => code,
    }
}

fn source_refresh(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let url = match args.words.as_slice() {
        [] => format!("{}/extension-sources/refresh", daemon.url()),
        [repo] => source_endpoint(daemon, repo, &["refresh"]),
        _ => return usage("`pdo ext source refresh` takes at most one Source"),
    };
    match call(daemon, daemon.client.post(url)) {
        Ok((_, body)) => print(args, &body, || match &body {
            Value::Array(sources) => sources.iter().map(source_line).collect(),
            one => vec![source_line(one)],
        }),
        Err(code) => code,
    }
}

fn source_token(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let repo = match source(args, "`pdo ext source token`") {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    let token = match token(args) {
        Ok(Some(token)) => token,
        Ok(None) => {
            return usage("`pdo ext source token` needs `--token-stdin` (or `--token <t>`)")
        }
        Err(code) => return code,
    };
    let request = daemon
        .client
        .put(source_endpoint(daemon, repo, &["token"]))
        .json(&serde_json::json!({ "token": token }));
    match call(daemon, request) {
        Ok((_, body)) => print(args, &body, || vec![source_line(&body)]),
        Err(code) => code,
    }
}

pub(super) fn marketplace(daemon: &Daemon) -> Result<Value, ExitCode> {
    call(
        daemon,
        daemon.client.get(format!("{}/marketplace", daemon.url())),
    )
    .map(|(_, body)| body)
}

fn available(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let body = match marketplace(daemon) {
        Ok(body) => body,
        Err(code) => return code,
    };
    print(args, &body, || {
        body["extensions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(listing_line)
            .collect()
    })
}

fn install(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let [id] = args.words.as_slice() else {
        return usage(
            "`pdo ext install` needs `--file <path>`, or the id of an extension a Source publishes",
        );
    };
    let body = match marketplace(daemon) {
        Ok(body) => body,
        Err(code) => return code,
    };
    let listing = match pick(&body, id, args.source.as_deref()) {
        Ok(listing) => listing,
        Err(why) => {
            eprintln!("Error: {why}");
            return ExitCode::FAILURE;
        }
    };
    let version = match choose_version(listing, args.version.as_deref()) {
        Ok(version) => version,
        Err(why) => {
            eprintln!("Error: {why}");
            return ExitCode::FAILURE;
        }
    };
    let name = listing["name"].as_str().unwrap_or(id);
    if !args.accept {
        let powers = &version_of(listing, &version)["powers"];
        if args.json {
            println!("{}", unconfirmed_json(name, powers));
            return ExitCode::FAILURE;
        }
        eprintln!("What {name} {version} will do in PDO:");
        for line in powers_text(powers) {
            eprintln!("{line}");
        }
        eprintln!("Error: nothing was installed. {}", accept_hint(name));
        return ExitCode::FAILURE;
    }
    let request = daemon
        .client
        .post(format!("{}/marketplace/install", daemon.url()))
        .json(&serde_json::json!({
            "source": listing["source"],
            "id": id,
            "version": version,
            "confirmed": true,
        }));
    match call_as(daemon, request, args.json) {
        Ok((_, body)) => print(args, &body, || {
            vec![format!(
                "{} {} is installed.",
                body["name"].as_str().unwrap_or(name),
                body["version"].as_str().unwrap_or_default()
            )]
        }),
        Err(code) => code,
    }
}

fn accept_hint(name: &str) -> String {
    format!("Add `--accept-capabilities` to confirm that you saw what {name} will do in PDO.")
}

/// The refusal of an install without `--accept-capabilities`, for `--json`:
/// the daemon's refusal (`error`, `message`, `powers`), the same `powers`.
fn unconfirmed_json(name: &str, powers: &Value) -> Value {
    serde_json::json!({
        "error": "confirmation_required",
        "message": format!("nothing was installed. {}", accept_hint(name)),
        "powers": powers,
    })
}

/// The Pouvoirs déclarés of a version, as the daemon wrote them, in the lines
/// the CLI prints: the same list and warning as the screen.
fn powers_text(powers: &Value) -> Vec<String> {
    match serde_json::from_value::<crate::installed::Powers>(powers.clone()) {
        Ok(powers) => powers.text(),
        Err(_) => vec!["  (the daemon gave no list)".to_string()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_marketplace_gestures_are_told_from_an_install_of_a_file() {
        assert!(handles("source", &args(&["list"])));
        assert!(handles("available", &[]));
        assert!(handles("update", &args(&["demo"])));
        assert!(handles("purge", &args(&["demo", "--yes"])));
        assert!(handles(
            "install",
            &args(&["demo", "--accept-capabilities"])
        ));
        assert!(!handles("install", &args(&["--file", "/x"])));
        assert!(!handles("list", &[]));
    }

    #[test]
    fn the_powers_print_as_the_screen_lists_them() {
        let powers = serde_json::json!({
            "lines": [
                {"group": "rights", "label": "Decides who may do what in every Projet", "origin": "authorize"},
                {"group": "does", "label": "Uses the hook on_tick, which this PDO cannot describe", "origin": "on_tick", "unknown": true},
            ],
            "warning": {"title": "Runs with PDO's rights, unconfined", "text": "It can read."},
        });
        assert_eq!(
            powers_text(&powers),
            [
                "  Rights and identity:",
                "    ! Decides who may do what in every Projet  (authorize)",
                "  - Uses the hook on_tick, which this PDO cannot describe  (on_tick)",
                "Runs with PDO's rights, unconfined: It can read.",
            ]
        );
    }

    #[test]
    fn an_unconfirmed_install_in_json_is_the_daemon_s_refusal_with_the_powers() {
        let powers = serde_json::json!({"lines": [], "warning": {"title": "t", "text": "x"}});
        let refusal = unconfirmed_json("Demo", &powers);
        let mut keys: Vec<&str> = refusal
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["error", "message", "powers"]);
        assert_eq!(refusal["error"], "confirmation_required");
        assert_eq!(refusal["powers"], powers);
        assert!(refusal["message"]
            .as_str()
            .unwrap()
            .contains("--accept-capabilities"));
    }

    #[test]
    fn a_default_source_says_so_on_its_line() {
        let line = |default: bool| {
            source_line(&serde_json::json!({
                "repo": "acme/tools", "access": "public", "extension_count": 2,
                "last_read_at": "2026-12-07T10:00:00Z", "default": default,
            }))
        };
        assert!(line(true).starts_with("acme/tools (default)\tpublic\t2 extension(s)"));
        assert!(line(false).starts_with("acme/tools\tpublic"));
    }

    #[test]
    fn the_arguments_are_read_in_any_order() {
        let parsed = parse(&args(&[
            "demo",
            "--source",
            "acme/tools",
            "--accept-capabilities",
            "--json",
        ]))
        .unwrap();
        assert_eq!(parsed.words, ["demo"]);
        assert_eq!(parsed.source.as_deref(), Some("acme/tools"));
        assert!(parsed.accept && parsed.json);
        assert!(parse(&args(&["--nope"])).is_err());
        assert!(parse(&args(&["--version"])).is_err());
    }
}
