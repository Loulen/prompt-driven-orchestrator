//! The files of a node told as text: a Run, what was written on its blackboard, then what the panel
//! of the node shows and what its completion answers.
//!
//! ```text
//! start -> plan
//! > run_started
//! > node_started plan#1
//! = plan/iter-1/out/output.md ---|verdict: PASS|---|Done.
//! ? plan#1
//!   in in
//!     _input/output.md, absent
//!   out out
//!     plan/iter-1/out/output.md, 30 bytes, @1.5 {"verdict":"PASS"}
//!   complete
//! ```
//!
//! - The first lines are the pipeline, as in [`crate::domain::graph_text`].
//! - `> ` is an event of the Run, as in [`crate::domain::journal`]: event `n` happens at minute `n`.
//! - `= ` writes a file, half a minute after the last event or at the minute that follows `@`. A `|`
//!   starts a new line. A path that ends with `/` is an empty folder.
//! - `- ` removes a file. `^` has git commit all that is there.
//! - `? ` asks for a lap of a node. A value at its default is not told.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};

use pdo_runner::adapters::embedded::testing::reads;
use serde_json::json;

use super::super::*;
use crate::application::node::outputs::{validate, ValidationError};
use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::domain::{graph_text, journal};

/// Fails with what the sheet should read when it does not.
#[track_caller]
pub(super) fn follow(sheet: &str) {
    let journal: String = sheet
        .lines()
        .skip_while(|line| line.trim().is_empty())
        .map(|line| format!("{}\n", line.trim_end()))
        .collect();
    let told = told(&journal);
    pretty_assertions::assert_str_eq!(told.trim_end(), journal.trim_end());
}

fn told(sheet: &str) -> String {
    let is_step = |line: &&str| line.starts_with(['>', '=', '-', '^', '?', ' ']);
    let graph: String = sheet
        .lines()
        .take_while(|line| !is_step(line))
        .map(|line| format!("{line}\n"))
        .collect();
    let mut run = Played::new(&graph);
    let mut out = graph;
    for line in sheet.lines().skip_while(|line| !is_step(line)) {
        if !line.starts_with(' ') {
            out += &format!("{line}\n{}", run.step(line));
        }
    }
    out
}

struct Played {
    repo: tempfile::TempDir,
    pipeline: PipelineDef,
    journal: String,
}

impl Played {
    fn new(graph: &str) -> Self {
        let file = graph_text::pipeline(graph).to_string();
        let parsed = pdo_pipeline::domain::pipeline::parse_pipeline(&file).unwrap();
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".pdo/artifacts")).unwrap();
        Self {
            repo,
            pipeline: parsed.pipeline,
            journal: String::new(),
        }
    }

    fn artifacts(&self) -> PathBuf {
        self.repo.path().join(".pdo/artifacts")
    }

    fn step(&mut self, line: &str) -> String {
        match line.split_once(' ').unwrap_or((line, "")) {
            (">", _) => self.journal += &format!("{line}\n"),
            ("=", file) => self.write(file),
            ("-", path) => std::fs::remove_file(self.artifacts().join(path)).unwrap(),
            ("^", _) => self.commit(),
            ("?", lap) => {
                let (node, iter) = lap.split_once('#').unwrap();
                return self.answer(node, iter.parse().unwrap());
            }
            _ => panic!("{line}"),
        }
        String::new()
    }

    fn write(&self, told: &str) {
        let (path, text) = told.split_once(' ').unwrap_or((told, ""));
        let path_on_disk = self.artifacts().join(path);
        if path.ends_with('/') {
            return std::fs::create_dir_all(path_on_disk).unwrap();
        }
        let (minute, text) = match text.strip_prefix('@') {
            Some(told) => {
                let (minute, text) = told.split_once(' ').unwrap_or((told, ""));
                (minute.parse().unwrap(), text)
            }
            None => (self.journal.lines().count() as f64 - 0.5, text),
        };
        std::fs::create_dir_all(path_on_disk.parent().unwrap()).unwrap();
        std::fs::write(&path_on_disk, text.replace('|', "\n")).unwrap();
        let start: chrono::DateTime<chrono::Utc> = journal::at(0).parse().unwrap();
        let minute_before = SystemTime::from(start) - Duration::from_secs(60);
        let written = minute_before + Duration::from_secs_f64(60.0 * (minute + 1.0));
        let file = std::fs::File::options().write(true).open(path_on_disk);
        file.unwrap().set_modified(written).unwrap();
    }

    fn commit(&self) {
        for command in ["init -q", "add -f .", "commit -q -m all"] {
            let git = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(command.split(' '))
                .current_dir(self.repo.path())
                .output()
                .unwrap();
            assert!(git.status.success(), "git {command}: {git:?}");
        }
    }

    fn answer(&self, node: &str, iter: i64) -> String {
        let artifacts = self.artifacts();
        let run = journal::run(&self.journal);
        let vars = resolve_run_variables(&self.pipeline, &journal::events(&self.journal));
        let io = resolve(
            reads().as_ref(),
            &self.pipeline,
            &artifacts,
            node,
            iter,
            &run,
            &vars,
        );
        let mut out = String::new();
        for (side, ports) in [("in", &io.inputs), ("out", &io.outputs)] {
            for port in ports {
                let kind = kind(port.port_type);
                let several = when(port.repeated, ", several");
                let missing = when(port.missing, ", missing");
                out += &format!("  {side} {}{kind}{several}{missing}\n", port.port);
                out += &files(&port.files);
            }
        }
        for live in &io.live {
            let declared = when(live.declared, ", declared");
            let kind = kind(live.port_type);
            out += &format!("  live {}{kind}{declared}: {}", live.name, live.path);
            let updated = live.updated_at.as_deref().map(minute);
            out += &updated.map_or("\n".into(), |at| format!(", {at}\n"));
            out += &files(&live.files);
            for warning in &live.schema_warnings {
                out += &format!("    {}: {}\n", warning.field, warning.reason);
            }
        }
        out + &match validate(&self.pipeline, node, iter, &artifacts) {
            Ok(()) => "  complete\n".into(),
            Err(ValidationError::MissingOutputs(ports)) => {
                format!("  incomplete: {}\n", ports.join(", "))
            }
            Err(ValidationError::FrontmatterMismatch(violations)) => {
                let told = violations
                    .iter()
                    .map(|it| format!("    {}, {}: {}\n", it.port, it.field, it.reason));
                let mut told: Vec<String> = told.collect();
                told.sort();
                format!("  refused\n{}", told.concat())
            }
        }
    }
}

fn kind(port_type: PortType) -> String {
    match port_type {
        PortType::Markdown => String::new(),
        other => format!(" ({})", json!(other).as_str().unwrap()),
    }
}

fn files(files: &[FileInfo]) -> String {
    let told = files.iter().map(|file| {
        let size = match (file.exists, file.size) {
            (true, Some(size)) => format!(", {size} bytes"),
            (false, None) => ", absent".into(),
            odd => format!(", {odd:?}"),
        };
        let at = file.modified_at.as_deref().map(minute);
        let at = at.map_or(String::new(), |at| format!(", {at}"));
        let inherited = when(file.inherited, ", inherited");
        // As they go on the wire: `json!` would sort them.
        let fields = file.frontmatter.as_ref();
        let fields = fields.map(|fields| serde_json::to_string(fields).unwrap());
        let fields = fields.map_or(String::new(), |fields| format!(" {fields}"));
        format!("    {}{size}{at}{inherited}{fields}\n", file.path)
    });
    told.collect()
}

/// `@2.5` for a date in the form of the wire, the date itself for another one.
fn minute(date: &str) -> String {
    let half_minutes = (-1..200).map(|n: i32| (f64::from(n) / 2.0, n));
    let start: chrono::DateTime<chrono::Utc> = journal::at(0).parse().unwrap();
    let mut told = half_minutes.map(|(minute, n)| {
        let at = start + chrono::Duration::seconds(30 * i64::from(n));
        let at = at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        (at, format!("@{minute}"))
    });
    let found = told.find(|(at, _)| at == date);
    found.map_or(date.to_string(), |(_, minute)| minute)
}

fn when(yes: bool, said: &str) -> &str {
    if yes {
        said
    } else {
        ""
    }
}
