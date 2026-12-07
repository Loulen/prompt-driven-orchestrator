//! `pdo ext update <id> [--source <source>] [--version <v>] [--yes]` and
//! `pdo ext purge <id> [--yes]`: the CLI twin of the Update, Versions and Purge
//! gestures of the Marketplace.
//!
//! - `update` runs the newest compatible version, or the one named (an older one
//!   rolls back); `--yes` confirms what a roll back, or an extension that
//!   answers authorization or identity, asks to confirm;
//! - `purge` deletes the data folder a removed extension left; without `--yes`
//!   it says what it would delete.

use std::process::ExitCode;

use super::choice::{choose_version, pick_installed};
use super::gestures::{call, call_as};
use super::market::{marketplace, print, usage, Arguments};
use super::Daemon;

pub(super) fn update(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let [id] = args.words.as_slice() else {
        return usage("`pdo ext update` needs the id of an installed extension");
    };
    let body = match marketplace(daemon) {
        Ok(body) => body,
        Err(code) => return code,
    };
    let listing = match pick_installed(&body, id, args.source.as_deref()) {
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
    let request = daemon
        .client
        .post(format!("{}/marketplace/update", daemon.url()))
        .json(&serde_json::json!({
            "source": listing["source"],
            "id": id,
            "version": version,
            "confirmed": args.yes,
        }));
    match call_as(daemon, request, args.json) {
        Ok((_, body)) => print(args, &body, || {
            vec![format!(
                "{} now runs {}. Its data is kept.",
                body["name"].as_str().unwrap_or(id),
                body["version"].as_str().unwrap_or_default()
            )]
        }),
        Err(code) => code,
    }
}

pub(super) fn purge(daemon: &Daemon, args: &Arguments) -> ExitCode {
    let [id] = args.words.as_slice() else {
        return usage("`pdo ext purge` needs the id of a removed extension");
    };
    let url = format!("{}/installed-extensions/{id}/data", daemon.url());
    let kept = match call(daemon, daemon.client.get(&url)) {
        Ok((_, body)) => body,
        Err(code) => return code,
    };
    let what = format!(
        "{} ({} bytes)",
        kept["path"].as_str().unwrap_or("?"),
        kept["bytes"].as_u64().unwrap_or(0)
    );
    if !args.yes {
        eprintln!(
            "Error: nothing was deleted. This would delete {what}: run it again with `--yes` to confirm."
        );
        return ExitCode::FAILURE;
    }
    match call(daemon, daemon.client.delete(&url)) {
        Ok((_, body)) => print(args, &body, || {
            vec![format!("{id}'s data is deleted: {what}.")]
        }),
        Err(code) => code,
    }
}
