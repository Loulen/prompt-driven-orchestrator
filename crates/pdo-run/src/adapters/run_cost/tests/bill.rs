//! A Run's bill told as text: what its sessions wrote, then what each of them cost.
//!
//! ```text
//! > node_started build#1 {"harness": "claude", "session_id": "s1", "model": "opus"}
//! + claude s1: m1 claude-opus-4-8 in 1000000 out 10
//!   build @0, claude: $5.00025 derived
//!     claude-opus-4-8: $5.00025 estimated, 1000000 in 10 out
//!   total $5.00025
//!     claude $5.00025 derived
//! ```
//!
//! - `> ` is an event of the Run, as in [`crate::domain::journal`]. `@n` is the n-th of them.
//! - `+ ` is a line added to a session's file: the harness, `claude@<folder>` for one that was given
//!   its own `CLAUDE_CONFIG_DIR`; the folder it worked in when it is not the Run's `worktree`, after
//!   `<run>:` for another Run; its id. Then a message of Claude Code, `<id>/<request> <model>` and
//!   its tokens by kind, or the line itself when it is JSON.
//! - `% ` is a loop of the pipeline, its kind and its nodes.
//!
//! A value after `?` was asked for, not seen in the session. `~` is the home folder.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use pdo_harness::pi_session::session_dir_name;
use pdo_pipeline::domain::pipeline::LoopRegion;
use pdo_workspace::domain::worktree_layout::default_run_dir;
use serde_json::{json, Value};

use super::super::*;
use crate::domain::event::Event;
use crate::domain::journal::events;
use crate::domain::run_cost::loop_cost::loop_costs;
use crate::domain::run_cost::usage::TokenTotals;
use crate::domain::state::LoopCost;

const RUN: &str = "run-1";

/// Fails with what the bill should read when it does not.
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
    let mut machine = Machine::new();
    let mut out = String::new();
    let mut to_bill = false;
    for line in sheet.lines() {
        if line.starts_with(['>', '+', '%']) {
            machine.read(line);
            out += &format!("{line}\n");
            to_bill = true;
        } else if std::mem::take(&mut to_bill) {
            out += &machine.bill();
        }
    }
    if to_bill {
        out += &machine.bill();
    }
    out
}

/// The home folder the sessions wrote in, and the Run as the sheet tells it so far.
struct Machine {
    home: tempfile::TempDir,
    journal: String,
    loops: Vec<LoopRegion>,
    minute: u64,
}

impl Machine {
    fn new() -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
            journal: String::new(),
            loops: Vec::new(),
            minute: 0,
        }
    }

    fn at_home(&self, path: &str) -> PathBuf {
        self.home.path().join(path)
    }

    fn read(&mut self, line: &str) {
        let line = line.replace("~/", &format!("{}/", self.home.path().display()));
        match line.split_at(1) {
            (">", _) => self.journal += &format!("{line}\n"),
            ("+", written) => self.write(written.trim_start()),
            (_, region) => self.loops.push(loop_of(region)),
        }
    }

    /// One more line in a session's file, a minute after the last one.
    fn write(&mut self, told: &str) {
        let (place, line) = told.split_once(": ").unwrap();
        let place: Vec<&str> = place.split(' ').collect();
        let (harness, folder, session) = match place[..] {
            [harness, session] => (harness, "worktree", session),
            [harness, folder, session] => (harness, folder, session),
            _ => panic!("{told}"),
        };
        let (run, tree) = folder.split_once(':').unwrap_or((RUN, folder));
        let folder = default_run_dir(&self.at_home("repo"), run).join(tree);
        let stores = HarnessStores::from_home(self.home.path());
        let file = match harness.split_once('@').unwrap_or((harness, ".claude")) {
            ("copilot", _) => stores.copilot.join(session).join("events.jsonl"),
            ("pi", _) => {
                let sessions = stores.pi.join(session_dir_name(&folder));
                sessions.join(format!("2026-01-01T00-00-00-000Z_{session}.jsonl"))
            }
            (_, config) => {
                let projects = self.at_home(config).join("projects");
                let project = projects.join(cc_project_dirname(&folder));
                project.join(format!("{session}.jsonl"))
            }
        };
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut file = OpenOptions::new().create(true).append(true).open(file);
        let file = file.as_mut().unwrap();
        writeln!(file, "{}", message(line)).unwrap();
        self.minute += 1;
        let written = UNIX_EPOCH + Duration::from_secs(60 * self.minute);
        file.set_modified(written).unwrap();
    }

    /// The bill as it is now, the same with and without the memo.
    fn bill(&self) -> String {
        let events = events(&self.journal);
        let claude = self.at_home(".claude/projects");
        let stores = HarnessStores::from_home(self.home.path());
        let run_dir = default_run_dir(&self.at_home("repo"), RUN);
        let prices = PriceTable::builtin();
        let bill = compute_run_cost_breakdown(&events, &claude, &stores, &run_dir, &prices);
        for _ in 0..2 {
            let kept = compute_run_cost_breakdown_cached(
                &events, &claude, &stores, &run_dir, RUN, &prices,
            );
            assert_eq!(kept, bill, "the memo is late");
        }
        self.lines(&events, &bill)
    }

    fn lines(&self, events: &[Event], bill: &RunCostBreakdown) -> String {
        let mut out = String::new();
        for execution in &bill.contributions {
            out += &format!("  {}\n", of_execution(execution));
            for slice in &execution.model_slices {
                out += &format!("    {}\n", of_slice(slice));
            }
        }
        let loops = loop_costs(bill, events, &self.loops);
        for region in &self.loops {
            match loops.get(&region.id) {
                Some(cost) => out += &of_loop(&region.id, cost),
                None => out += &format!("  loop {}: nothing yet\n", region.id),
            }
        }
        match &bill.cost {
            Some(cost) => out + &of_total(cost),
            None => out + "  no total\n",
        }
    }
}

/// `<id> bounded|collection <node> <node>…`
fn loop_of(told: &str) -> LoopRegion {
    let mut words = told.split_whitespace().map(String::from);
    LoopRegion {
        id: words.next().unwrap(),
        kind: serde_json::from_value(json!(words.next())).unwrap(),
        members: words.collect(),
        max_iter: None,
        max_cost_usd: None,
        over: None,
    }
}

/// A line of a Claude Code transcript, from `<id>/<request> <model> <kind> <tokens>…`.
fn message(told: &str) -> String {
    if told.starts_with('{') {
        return told.into();
    }
    let words: Vec<&str> = told.split(' ').collect();
    let (id, request) = match words[0].split_once('/') {
        Some((id, request)) => (Some(id), Some(request)),
        None => (Some(words[0]).filter(|id| *id != "-"), None),
    };
    let mut usage = json!({});
    for tokens in words[2..].chunks(2) {
        let count: u64 = tokens[1].parse().unwrap();
        let split = |usage: &mut Value, key: &str| usage["cache_creation"][key] = json!(count);
        match tokens[0] {
            "in" => usage["input_tokens"] = json!(count),
            "out" => usage["output_tokens"] = json!(count),
            "read" => usage["cache_read_input_tokens"] = json!(count),
            "write" => usage["cache_creation_input_tokens"] = json!(count),
            "write-5m" => split(&mut usage, "ephemeral_5m_input_tokens"),
            "write-1h" => split(&mut usage, "ephemeral_1h_input_tokens"),
            kind => panic!("{kind} in {told}"),
        }
    }
    let message = json!({"id": id, "model": words[1], "usage": usage});
    json!({"type": "assistant", "requestId": request, "message": message}).to_string()
}

fn of_execution(it: &CostContribution) -> String {
    let who = match (it.scope, &it.node_id, it.started_event) {
        (CostScope::Node, Some(node), Some(event)) => format!("{node} @{event}"),
        (CostScope::Node, None, Some(event)) => format!("(no node) @{event}"),
        (CostScope::Infrastructure, None, None) => "infrastructure".into(),
        (CostScope::Unassigned, None, None) => "unassigned".into(),
        odd => format!("{odd:?}"),
    };
    let read = (it.readable_executions, it.executions);
    let read = match (it.usd, read) {
        (Some(_), (1, 1)) | (None, (0, 1)) => String::new(),
        (_, (read, of)) => format!(", {read} of {of} read"),
    };
    format!(
        "{who}, {}: {}{}{}{}{read}{}{}",
        it.harness,
        dollars(it.usd),
        of_form(it.form),
        when(it.reported_in_usd, " in dollars"),
        when(it.partial, " at least"),
        list("unpriced", &it.unpriced_models),
        list("because", &it.unavailable_reasons),
    )
}

fn of_slice(it: &ModelEffortSlice) -> String {
    let effort = match (&it.effort, it.effort_observed) {
        (None, None) => String::new(),
        (Some(effort), Some(true)) => format!(" {effort}"),
        (Some(effort), Some(false)) => format!(" ?{effort}"),
        odd => format!(" {odd:?}"),
    };
    let provider = it.provider.as_ref().map(|name| format!(" by {name}"));
    let executions = match it.executions {
        1 => String::new(),
        n => format!(", {n} sessions"),
    };
    format!(
        "{}{}{effort}{}: {}{}{}{executions}{}{}{}",
        when(!it.model_observed, "?"),
        it.model,
        provider.unwrap_or_default(),
        dollars(it.usd),
        when(it.estimated, " estimated"),
        when(it.partial, " at least"),
        it.tokens.as_ref().map(of_tokens).unwrap_or_default(),
        list("unpriced", &it.unpriced_models),
        list("because", &it.missing_reasons),
    )
}

fn of_loop(id: &str, it: &LoopCost) -> String {
    assert_eq!(it.cap_usd, None, "the caller sets the cap");
    let mut out = format!(
        "  loop {id}: {}{}{}, {} of {} read{}{}\n",
        dollars(it.usd),
        when(it.estimated, " estimated"),
        when(it.partial, " at least"),
        it.readable_executions,
        it.executions,
        list("unpriced", &it.unpriced_models),
        list("because", &it.unavailable_reasons),
    );
    for node in &it.members {
        out += &format!(
            "    {}: {}{}{}, {} started\n",
            node.node_id,
            dollars(node.usd),
            when(node.estimated, " estimated"),
            when(node.partial, " at least"),
            node.executions,
        );
    }
    out
}

fn of_total(it: &CostStat) -> String {
    let mut out = format!(
        "  total {}{}{}{}\n",
        dollars(Some(it.usd)),
        when(it.partial, " at least"),
        list("unpriced", &it.unpriced_models),
        list("no cost from", &it.uncosted_harnesses),
    );
    for harness in &it.by_harness {
        out += &format!(
            "    {} {}{}{}{}{}\n",
            harness.harness,
            dollars(Some(harness.usd)),
            of_form(Some(harness.form)),
            when(harness.reported_in_usd, " in dollars"),
            when(harness.partial, " at least"),
            list("unpriced", &harness.unpriced_models),
        );
    }
    out
}

fn of_tokens(it: &TokenTotals) -> String {
    let kinds = [
        (it.input, "in"),
        (it.output, "out"),
        (it.cache_read, "read"),
        (it.cache_write, "write"),
    ];
    let kinds = kinds.iter().filter(|(count, _)| *count > 0);
    let kinds: Vec<String> = kinds
        .map(|(count, kind)| format!("{count} {kind}"))
        .collect();
    format!(", {}", kinds.join(" "))
}

fn of_form(form: Option<CostForm>) -> &'static str {
    match form {
        None => "",
        Some(CostForm::Derived) => " derived",
        Some(CostForm::Reported) => " reported",
    }
}

fn dollars(usd: Option<f64>) -> String {
    match usd {
        Some(usd) => format!("${}", (usd * 1e6).round() / 1e6),
        None => "no cost".into(),
    }
}

fn when(yes: bool, said: &str) -> &str {
    if yes {
        said
    } else {
        ""
    }
}

fn list(label: &str, items: &[String]) -> String {
    match items {
        [] => String::new(),
        _ => format!(", {label} {}", items.join(" + ")),
    }
}
