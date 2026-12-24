//! `pdo secret`: the Secrets confiés of a Run (CONTEXT.md). `set` gives one,
//! typed without echo or read from the standard input; `list` names them;
//! `exec` runs one command with one of them in its environment, read from the
//! Dossier privé of the Run the session is in. None prints a value.

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use pdo_extension_api::RUN_SECRETS_DIR;
use pdo_platform::adapters::cli::daemon::{exit_code, print_json, segment, Daemon};
use pdo_runner::domain::contract::private_dir::RUN_PRIVATE_DIR_ENV;
use pdo_workspace::domain::declared_env::name_refusal;
use rustix::termios::{tcgetattr, tcsetattr, LocalModes, OptionalActions, Termios};
use serde_json::{json, Value};

/// `pdo secret exec` could not run the command: no such secret, no Run. As
/// `env` and `docker run`, so that the command's own codes stay its own.
const EXIT_NOT_STARTED: u8 = 125;
/// The command is there and cannot be run.
const EXIT_NOT_RUNNABLE: u8 = 126;
/// There is no such command.
const EXIT_NO_COMMAND: u8 = 127;

/// What a terminal hands over of one typed line at most: a longer one is cut
/// without a word.
const LONGEST_TYPED: usize = 4095;

#[derive(Subcommand, Debug)]
pub enum SecretAction {
    /// Give the Run a secret: typed without echo, or read from the standard
    /// input (`pdo secret set NAME < file`, its last newline left out). Its
    /// nodes can use it until the Run ends. Given again, it replaces the one
    /// of that name.
    Set {
        /// Its name, the variable `pdo secret exec` sets: letters, digits and `_`.
        name: String,
        /// The Run. Default: `PDO_RUN_ID`, the Run of the node session.
        #[arg(long)]
        run: Option<String>,
    },
    /// Run a command with a secret of this Run in its environment, for that
    /// command only. From a node session. Exits as the command does; 125 when
    /// the Run has no such secret, 126 or 127 when the command cannot be run.
    Exec {
        /// The secret, and the variable that holds it.
        name: String,
        /// The command and its arguments, after `--`.
        #[arg(last = true, required = true)]
        command: Vec<OsString>,
    },
    /// The names of the secrets of the Run, one by line. Never a value.
    List {
        /// The Run. Default: `PDO_RUN_ID`, the Run of the node session.
        #[arg(long)]
        run: Option<String>,
        /// Print the daemon's answer.
        #[arg(long)]
        json: bool,
    },
}

pub fn run_secret(action: SecretAction) -> ExitCode {
    match action {
        SecretAction::Set { name, run } => exit_code(set(&name, run)),
        SecretAction::List { run, json } => exit_code(list(run, json)),
        SecretAction::Exec { name, command } => exec(&name, &command),
    }
}

fn run_of(run: Option<String>) -> Result<String> {
    run.or_else(|| std::env::var("PDO_RUN_ID").ok())
        .filter(|id| !id.trim().is_empty())
        .context("no Run: name it with --run <run-id>, or call this from a node session")
}

fn set(name: &str, run: Option<String>) -> Result<()> {
    let run_id = run_of(run)?;
    // Before anything is typed.
    if let Some(refusal) = name_refusal(name) {
        bail!(refusal);
    }
    let value = if std::io::stdin().is_terminal() {
        typed(name)?
    } else {
        piped(std::io::stdin().lock())?
    };
    let (r, n) = (segment(&run_id), segment(name));
    Daemon::from_env()
        .put(
            &format!("/runs/{r}/secrets/{n}"),
            &json!({ "value": value }),
        )?
        .ok()?;
    println!("{name} given to Run {run_id}, until it ends");
    Ok(())
}

/// The standard input whole, its last newline left out.
fn piped(mut input: impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes).context("cannot read stdin")?;
    let mut value = text(bytes)?;
    if value.ends_with('\n') {
        value.pop();
        if value.ends_with('\r') {
            value.pop();
        }
    }
    Ok(value)
}

/// `bytes` as text; the error quotes none of it.
fn text(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes)
        .ok()
        .context("the secret is not UTF-8 text")
}

/// One line typed in the terminal, which shows none of it.
fn typed(name: &str) -> Result<String> {
    let mut line = Vec::new();
    {
        // Before the prompt: nothing typed at its sight is shown nor lost.
        let _silent = Silent::stdin()?;
        eprint!("Value of {name} (not shown): ");
        let _ = std::io::stderr().flush();
        std::io::BufRead::read_until(&mut std::io::stdin().lock(), b'\n', &mut line)
            .context("cannot read the terminal")?;
    }
    if line.len() >= LONGEST_TYPED {
        bail!(
            "a terminal cuts a line this long: give it on the standard input \
             (pdo secret set {name} < file)"
        );
    }
    piped(line.as_slice())
}

/// The terminal without echo, given back as it was.
struct Silent(Termios);

impl Silent {
    fn stdin() -> Result<Self> {
        let shown = tcgetattr(std::io::stdin()).context("cannot read the terminal's modes")?;
        let mut silent = shown.clone();
        silent.local_modes.remove(LocalModes::ECHO);
        // The newline alone, so that what follows starts its own line.
        silent.local_modes.insert(LocalModes::ECHONL);
        tcsetattr(std::io::stdin(), OptionalActions::Flush, &silent)
            .context("cannot turn the terminal's echo off")?;
        Ok(Self(shown))
    }
}

impl Drop for Silent {
    fn drop(&mut self) {
        let _ = tcsetattr(std::io::stdin(), OptionalActions::Flush, &self.0);
    }
}

fn list(run: Option<String>, json: bool) -> Result<()> {
    let run_id = run_of(run)?;
    let answer = secrets_of(&run_id)?;
    if json {
        print_json(&answer);
        return Ok(());
    }
    let names: Vec<&str> = answer["secrets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|secret| secret["name"].as_str())
        .collect();
    for name in &names {
        println!("{name}");
    }
    if names.is_empty() {
        eprintln!("Run {run_id} has no secret.");
    }
    let erased = erased(&answer);
    if !erased.is_empty() {
        eprintln!("Erased when the Run ended: {}.", erased.join(", "));
    }
    if let Some(why) = answer["unchecked"].as_str() {
        eprintln!("Its Runner could not be asked ({why}): these are those it was given.");
    }
    Ok(())
}

fn secrets_of(run_id: &str) -> Result<Value> {
    let r = segment(run_id);
    Daemon::from_env()
        .get(&format!("/runs/{r}/secrets"))?
        .ok()?
        .json()
}

fn erased(answer: &Value) -> Vec<&str> {
    let names = answer["erased"].as_array().into_iter().flatten();
    names.filter_map(Value::as_str).collect()
}

/// The command takes this process's place: its signals, its terminal and its
/// exit code are its own.
fn exec(name: &str, command: &[OsString]) -> ExitCode {
    let value = match read_secret(name) {
        Ok(value) => value,
        Err(e) => {
            eprintln!("Error: {e:#}");
            return ExitCode::from(EXIT_NOT_STARTED);
        }
    };
    let (program, args) = (&command[0], &command[1..]);
    let refused = std::process::Command::new(program)
        .args(args)
        .env(name, OsString::from_vec(value))
        .exec();
    eprintln!("Error: cannot run {}: {refused}", program.to_string_lossy());
    ExitCode::from(match refused.kind() {
        std::io::ErrorKind::NotFound => EXIT_NO_COMMAND,
        _ => EXIT_NOT_RUNNABLE,
    })
}

fn read_secret(name: &str) -> Result<Vec<u8>> {
    let dir = std::env::var_os(RUN_PRIVATE_DIR_ENV)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .with_context(|| {
            format!("{RUN_PRIVATE_DIR_ENV} is not set: run this from the session of a node")
        })?;
    match secret_in(&dir, name)? {
        Some(value) => Ok(value),
        None => bail!(missing(name)),
    }
}

/// The secret `name` of the Dossier privé `dir`.
fn secret_in(dir: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    // It names a file: nothing but a variable's name is looked up.
    if let Some(refusal) = name_refusal(name) {
        bail!(refusal);
    }
    match std::fs::read(dir.join(RUN_SECRETS_DIR).join(name)) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("cannot read the secret {name}")),
    }
}

/// Why the Run has no secret `name`, and what gives it one. The daemon says
/// whether it had one; unreachable, the answer stands without it.
fn missing(name: &str) -> String {
    let run_id = std::env::var("PDO_RUN_ID").unwrap_or_default();
    let had = secrets_of(&run_id).is_ok_and(|answer| erased(&answer).contains(&name));
    missing_sentence(name, &run_id, had)
}

fn missing_sentence(name: &str, run_id: &str, had: bool) -> String {
    let why = if had {
        format!("the secret {name} was erased when this Run ended, before it was reopened")
    } else {
        format!("no secret of this name in this Run: {name}")
    };
    format!("{why}. Ask the user to give it: pdo secret set {name} --run {run_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_on_the_standard_input_loses_its_last_newline_only() {
        for (given, kept) in [
            ("one\n", "one"),
            ("one\r\n", "one"),
            ("one\n\n", "one\n"),
            (" two\nlines ", " two\nlines "),
            ("", ""),
        ] {
            assert_eq!(piped(given.as_bytes()).unwrap(), kept);
        }
        let refused = piped(&b"zebra\xff"[..]).unwrap_err();
        assert!(!format!("{refused:?}").contains("zebra"), "{refused:?}");
    }

    #[test]
    fn a_secret_is_read_by_its_name_and_by_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(RUN_SECRETS_DIR)).unwrap();
        std::fs::write(dir.path().join(RUN_SECRETS_DIR).join("DEMO"), "a\n").unwrap();
        std::fs::write(dir.path().join("other"), "x").unwrap();

        assert_eq!(secret_in(dir.path(), "DEMO").unwrap().unwrap(), b"a\n");
        assert!(secret_in(dir.path(), "OTHER").unwrap().is_none());
        assert!(secret_in(dir.path(), "../other").is_err());
    }

    #[test]
    fn a_secret_missing_says_whether_the_run_had_it() {
        let never = missing_sentence("DEMO", "r1", false);
        assert!(never.starts_with("no secret of this name"), "{never}");
        let erased = missing_sentence("DEMO", "r1", true);
        assert!(erased.contains("erased when this Run ended"), "{erased}");
        for sentence in [never, erased] {
            assert!(sentence.ends_with("pdo secret set DEMO --run r1"));
        }
    }
}
