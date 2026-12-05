//! The Marketplace from the command line, the twin of the Marketplace screen
//! and of Settings › Extensions › Sources:
//!
//! - `pdo ext source add <owner/name> [--token-stdin | --token <t>]`,
//!   `source list`, `source remove <owner/name>`, `source refresh [<owner/name>]`,
//!   `source token <owner/name> (--token-stdin | --token <t>)`;
//! - `pdo ext available`: what the Sources publish;
//! - `pdo ext install <id> [--source <owner/name>] [--version <v>]
//!   --accept-capabilities`: the explicit flag is the confirmation the screen
//!   asks for.
//!
//! Each takes `--json` and prints what the daemon answers (the same data as the
//! screen); without it, one line per item. A token is best given on standard
//! input: an argument shows in the process list.

use std::io::Read;
use std::process::ExitCode;

use serde_json::Value;

use super::gestures::call;
use super::Daemon;

#[derive(Debug, Default, PartialEq, Eq)]
struct Arguments {
    json: bool,
    token: Option<String>,
    token_stdin: bool,
    source: Option<String>,
    version: Option<String>,
    accept: bool,
    words: Vec<String>,
}

fn parse(args: &[String]) -> Result<Arguments, String> {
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
        "source" | "available" => true,
        "install" => !args.iter().any(|a| a == "--file"),
        _ => false,
    }
}

const USAGE: &str = "Usage: pdo ext source add <owner/name> [--token-stdin] | list | remove <owner/name> | refresh [<owner/name>] | token <owner/name> --token-stdin; pdo ext available; pdo ext install <id> [--source <owner/name>] [--version <v>] --accept-capabilities [--json]";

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
        _ => unreachable!("only the gestures of the Marketplace reach here"),
    }
}

fn usage(why: &str) -> ExitCode {
    eprintln!("Error: {why}. {USAGE}");
    ExitCode::FAILURE
}

fn repo<'a>(args: &'a Arguments, what: &str) -> Result<&'a str, ExitCode> {
    match args.words.as_slice() {
        [repo] => Ok(repo),
        _ => Err(usage(&format!("{what} needs one repository, `owner/name`"))),
    }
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

fn print(args: &Arguments, body: &Value, lines: impl FnOnce() -> Vec<String>) -> ExitCode {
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
    let mut line = format!(
        "{}\t{}\t{} extension(s)\t{}",
        field("repo"),
        field("access"),
        source["extension_count"].as_u64().unwrap_or(0),
        field("last_read_at")
    );
    if let Some(error) = source["error"].as_str() {
        line.push_str(&format!("\terror: {error}"));
    }
    for problem in source["problems"].as_array().into_iter().flatten() {
        line.push_str(&format!("\tproblem: {}", problem.as_str().unwrap_or("?")));
    }
    line
}

fn source_add(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let repo = match repo(args, "`pdo ext source add`") {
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
    let repo = match repo(args, "`pdo ext source remove`") {
        Ok(repo) => repo,
        Err(code) => return code,
    };
    let request = daemon
        .client
        .delete(format!("{}/extension-sources/{repo}", daemon.url()));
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
        [repo] => format!("{}/extension-sources/{repo}/refresh", daemon.url()),
        _ => return usage("`pdo ext source refresh` takes at most one repository"),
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
    let repo = match repo(args, "`pdo ext source token`") {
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
        .put(format!("{}/extension-sources/{repo}/token", daemon.url()))
        .json(&serde_json::json!({ "token": token }));
    match call(daemon, request) {
        Ok((_, body)) => print(args, &body, || vec![source_line(&body)]),
        Err(code) => code,
    }
}

fn marketplace(daemon: &Daemon) -> Result<Value, ExitCode> {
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

/// One extension on one line: id, newest version, Source, whether it fits,
/// what is installed.
fn listing_line(listing: &Value) -> String {
    let field = |name: &str| listing[name].as_str().unwrap_or("-").to_string();
    let versions = listing["versions"].as_array().cloned().unwrap_or_default();
    let newest = versions.first().cloned().unwrap_or(Value::Null);
    let fits = if newest["compatible"].as_bool().unwrap_or(false) {
        "compatible".to_string()
    } else {
        format!(
            "incompatible: {}",
            newest["incompatibility"]["reason"].as_str().unwrap_or("?")
        )
    };
    let installed = match listing["installed"]["version"].as_str() {
        Some(version) => format!("installed {version}"),
        None => "not installed".to_string(),
    };
    format!(
        "{}\t{}\t{}\t{}\t{}\t{} version(s)",
        field("id"),
        newest["version"].as_str().unwrap_or("-"),
        field("source"),
        fits,
        installed,
        versions.len()
    )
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
        eprintln!("Capabilities of {name} {version}:");
        for capability in version_of(listing, &version)["capabilities"]
            .as_array()
            .into_iter()
            .flatten()
        {
            eprintln!("  - {}", capability.as_str().unwrap_or("?"));
        }
        eprintln!(
            "Error: nothing was installed. Add `--accept-capabilities` to confirm that you saw what {name} declares it will do."
        );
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
    match call(daemon, request) {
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

/// The listing of `id`, in `source` when named; an id two Sources publish needs one.
fn pick<'a>(body: &'a Value, id: &str, source: Option<&str>) -> Result<&'a Value, String> {
    let found: Vec<&Value> = body["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["id"] == id && source.is_none_or(|s| l["source"] == s))
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(format!(
            "no Source publishes an extension `{id}`{}; `pdo ext available` lists what they publish",
            source.map(|s| format!(" in {s}")).unwrap_or_default()
        )),
        many => Err(format!(
            "`{id}` is published by several Sources ({}): name one with `--source`",
            many.iter()
                .map(|l| l["source"].as_str().unwrap_or("?"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// The version asked for, else the newest that fits this instance.
fn choose_version(listing: &Value, wanted: Option<&str>) -> Result<String, String> {
    let versions = listing["versions"].as_array().cloned().unwrap_or_default();
    match wanted {
        Some(wanted) => match versions.iter().find(|v| v["version"] == wanted) {
            Some(v) if v["compatible"].as_bool().unwrap_or(false) => Ok(wanted.to_string()),
            Some(v) => Err(format!(
                "version {wanted} cannot be installed here: {}",
                v["incompatibility"]["reason"]
                    .as_str()
                    .unwrap_or("it does not fit")
            )),
            None => Err(format!("no version {wanted} is published")),
        },
        None => versions
            .iter()
            .find(|v| v["compatible"].as_bool().unwrap_or(false))
            .and_then(|v| v["version"].as_str().map(str::to_string))
            .ok_or_else(|| "no published version fits this instance".to_string()),
    }
}

fn version_of<'a>(listing: &'a Value, version: &str) -> &'a Value {
    listing["versions"]
        .as_array()
        .and_then(|vs| vs.iter().find(|v| v["version"] == version))
        .unwrap_or(&Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_marketplace_gestures_are_told_from_an_install_of_a_file() {
        assert!(handles("source", &args(&["list"])));
        assert!(handles("available", &[]));
        assert!(handles(
            "install",
            &args(&["demo", "--accept-capabilities"])
        ));
        assert!(!handles("install", &args(&["--file", "/x"])));
        assert!(!handles("list", &[]));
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

    fn body() -> Value {
        json!({"extensions": [
            {"id": "demo", "name": "Demo", "source": "acme/tools", "versions": [
                {"version": "2.0.0", "compatible": false, "incompatibility": {"reason": "too new"}},
                {"version": "1.0.0", "compatible": true, "capabilities": ["serve routes"]}]},
            {"id": "demo", "name": "Demo", "source": "acme/other", "versions": []}
        ]})
    }

    #[test]
    fn an_id_two_sources_publish_needs_a_source() {
        let body = body();
        assert!(pick(&body, "demo", None).unwrap_err().contains("--source"));
        assert!(pick(&body, "demo", Some("acme/tools")).is_ok());
        assert!(pick(&body, "nope", None).is_err());
    }

    #[test]
    fn the_newest_version_that_fits_is_the_default() {
        let body = body();
        let listing = pick(&body, "demo", Some("acme/tools")).unwrap();
        assert_eq!(choose_version(listing, None).unwrap(), "1.0.0");
        assert!(choose_version(listing, Some("2.0.0"))
            .unwrap_err()
            .contains("too new"));
        assert!(choose_version(listing, Some("9.9.9")).is_err());
    }
}
