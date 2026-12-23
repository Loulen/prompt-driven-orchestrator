//! What a session reads before it works, compared whole with the files of `golden/`.
//!
//! A new section is a field given in `with_everything`. After a change of the text,
//! `UPDATE_GOLDEN=1 cargo test -p pdo-run --lib prompt` writes the files again: read their diff.

use pdo_pipeline::domain::pipeline::{parse_pipeline, template_path_beside, template_sha256};
use pretty_assertions::{assert_eq, assert_str_eq};

use super::*;
use crate::domain::graph_text::pipeline;
use crate::domain::input_resolution::Absence;
use crate::domain::state::RepoPin;

mod disk;
mod manager;

/// `told` is what `golden/<name>` holds.
fn golden(name: &str, told: &str) {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/application/node/prompt/golden"
    );
    let file = Path::new(folder).join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, told).unwrap();
    }
    assert_str_eq!(told, std::fs::read_to_string(&file).unwrap(), "{name}");
}

type Variables = HashMap<String, serde_yaml::Value>;

/// The graph, closed by a node that has nothing to do with the one under test.
fn parsed(graph: &str) -> PipelineDef {
    parse_pipeline(&pipeline(&format!("{graph}\nlast -> end")).to_string())
        .unwrap()
        .pipeline
}

fn variables(yaml: &str) -> Variables {
    serde_yaml::from_str(yaml).unwrap()
}

/// The first lap of `node` with nothing around it.
fn alone<'a>(
    pipeline: &'a PipelineDef,
    node: &str,
    variables: &'a Variables,
) -> AugmentContext<'a> {
    AugmentContext {
        pipeline,
        node: pipeline.nodes.iter().find(|n| n.id == node).unwrap(),
        run_id: "20260101-120000-abc1234",
        iter: 1,
        artifacts_dir: Path::new("/run/artifacts"),
        variables,
        daemon_url: "http://localhost:5172",
        foreach_context: None,
        source_worktree_dir: None,
        shared_worktree_dir: None,
        input_images: Vec::new(),
        input_files: Vec::new(),
        start_prompt_present: false,
        source_iters: HashMap::new(),
        absent_sources: HashMap::new(),
        repeated_iters: HashMap::new(),
        secondary_repos: Vec::new(),
        reused_sub_worktree: false,
        interrupted_git_ops: &[],
        partial_outputs: &[],
        extension_preamble: None,
        public_url: None,
        question_tool_framed: question_tool_framed(None),
        source_branch: None,
    }
}

/// A node with every kind of input, output and live artifact.
const EVERYTHING: &str = r#"
start -> build.task
plan -> build.plan
notes -> build.notes repeated
sketch.bundle -> build.bundle
snaps.shots -> build.shots repeated
nothing -> build.pool repeated
later -> build.later
refused -> build.refused
build.spec -> end
node {"id": "sketch", "outputs": [{"name": "bundle", "port_type": "files"}]}
node {"id": "snaps", "outputs": [{"name": "shots", "port_type": "files"}]}
node {"id": "build", "interactive": true, "orchestrator": true, "free_live_artifacts": true, "interface_template": {"file": "../../grilling.html", "sha256": "SHA", "size": 6, "prompt": "Run this grilling in a page.\n"}, "outputs": [{"name": "spec", "instructions": "The plan.\n\n  One line per step, `$MAX` at most.\n", "frontmatter": {"verdict": {"type": "enum", "allowed": ["PASS", "FAIL"]}}}, {"name": "count", "frontmatter": {"score": {"type": "number"}}}, {"name": "cover", "port_type": "image", "instructions": "The front page."}, {"name": "slides", "port_type": "image_list", "instructions": "One per step."}, {"name": "page", "port_type": "html", "instructions": "The report."}, {"name": "exports", "port_type": "files", "instructions": "The data."}], "live_artifacts": [{"name": "progress", "instructions": "Where you are.", "frontmatter": {"step": {"type": "string"}}}, {"name": "board", "port_type": "html"}, {"name": "screens", "port_type": "image_list"}]}
"#;

const PAGE: &[u8] = b"Q1 \xc3\xa9\n";

fn everything() -> PipelineDef {
    parsed(&EVERYTHING.replace("SHA", &template_sha256(PAGE)))
}

/// Another repository of the Run `/run`, as its log pins it.
fn repo(alias: &str, base_branch: Option<&str>, read_only: bool) -> SecondaryRepoContext {
    let pin = RepoPin {
        repo: format!("/home/me/{alias}"),
        alias: alias.into(),
        sha: format!("{alias}111"),
        base_branch: base_branch.map(str::to_string),
        read_only,
    };
    let mut seen = secondary_repo_contexts(Path::new("/run"), &[pin]);
    seen.remove(0)
}

/// `build`, on the third lap of a Run where everything there is to say is said.
fn with_everything<'a>(
    pipeline: &'a PipelineDef,
    variables: &'a Variables,
    partial_outputs: &'a [PathBuf],
) -> AugmentContext<'a> {
    AugmentContext {
        iter: 3,
        foreach_context: Some(ForEachContext {
            current_item: "login".into(),
            current_iter: 3,
            total: 4,
        }),
        shared_worktree_dir: Some(Path::new("/run/worktree")),
        input_images: vec!["screen.png".into()],
        input_files: vec!["SPEC.md".into(), "data.json".into()],
        start_prompt_present: true,
        source_iters: HashMap::from([("plan".into(), 2), ("sketch".into(), 1)]),
        absent_sources: HashMap::from([
            ("later".into(), Absence::NotYet),
            ("refused".into(), Absence::NotTaken),
        ]),
        repeated_iters: HashMap::from([("notes".into(), vec![1, 3]), ("snaps".into(), vec![2])]),
        secondary_repos: vec![repo("sdk", Some("dev"), false), repo("docs", None, true)],
        partial_outputs,
        extension_preamble: Some("# House rules\n\nBe kind.\n\n"),
        public_url: Some("https://pdo.example"),
        question_tool_framed: question_tool_framed(Some("claude")),
        source_branch: Some("integration/x"),
        ..alone(pipeline, "build", variables)
    }
}

#[test]
fn an_agent_with_everything_reads_it_all_in_order() {
    let pipeline = everything();
    let variables = variables("MAX: 3");
    let partial = [PathBuf::from("/run/artifacts/build/iter-3/spec/output.md")];
    let context = with_everything(&pipeline, &variables, &partial);
    let prompt = build_full_prompt(&context, "Build it.");
    golden("everything.md", &prompt);
}

#[test]
fn an_agent_with_nothing_reads_who_it_is_and_how_it_completes() {
    let pipeline = parsed(r#"node {"id": "work"}"#);
    let none = Variables::new();
    let context = alone(&pipeline, "work", &none);
    let prompt = build_full_prompt(&context, "Do it.");
    golden("nothing.md", &prompt);
    let blank = AugmentContext {
        extension_preamble: Some(" \n"),
        ..alone(&pipeline, "work", &none)
    };
    assert_str_eq!(build_full_prompt(&blank, "Do it."), prompt);
    let pipeline = parsed(r#"node {"id": "work", "orchestrator": true}"#);
    let orchestrator = build_full_prompt(&alone(&pipeline, "work", &none), "Do it.");
    assert_eq!(
        orchestrator.strip_prefix(&prompt),
        Some("\n\n---\n\n/pdo-orchestrate\n")
    );
}

/// The sections of `prompt` titled `## title`, without the blank lines after them.
fn section<'a>(prompt: &'a str, title: &str) -> &'a str {
    let start = prompt.find(&format!("## {title}\n")).unwrap();
    let end = prompt[start + 3..].find("\n## ").map(|end| start + 3 + end);
    prompt[start..end.unwrap_or(prompt.len())].trim_end()
}

/// What a node started again finds in its own worktree, the lock of git first.
#[test]
fn an_isolated_node_is_told_what_its_worktree_holds() {
    let pipeline = parsed("start -> work\nwork -> end");
    let none = Variables::new();
    let told = |reused, ops: &[String]| {
        let context = AugmentContext {
            source_worktree_dir: Some(Path::new("/run/nodes/work/iter-1/worktree")),
            reused_sub_worktree: reused,
            interrupted_git_ops: ops,
            ..alone(&pipeline, "work", &none)
        };
        section(&build_preamble(&context), "Source code edits").to_string()
    };
    let ops = ["index.lock", "MERGE_HEAD", "rebase-merge", "BISECT_LOG"].map(String::from);
    let all = told(true, &ops);
    golden("worktree.md", &all);
    let (fresh, notices) = all.split_once("\n\n> **This worktree").unwrap();
    assert_str_eq!(told(false, &[]), fresh);
    let reused = notices.split("\n\n").next().unwrap();
    assert_str_eq!(
        told(true, &[]),
        format!("{fresh}\n\n> **This worktree{reused}")
    );
}

/// The first node of a pipeline that asks for no prompt works from its own instructions.
#[test]
fn the_first_node_is_told_whether_the_run_has_a_prompt() {
    let none = Variables::new();
    let told = |graph: &str, prompt: bool| {
        let pipeline = parsed(graph);
        let context = AugmentContext {
            start_prompt_present: prompt,
            ..alone(&pipeline, "work", &none)
        };
        section(&build_preamble(&context), "Inputs")
            .lines()
            .last()
            .unwrap()
            .to_string()
    };
    let optional = "start -> work\nset {\"prompt_required\": false}";
    assert_eq!(
        told("start -> work", false),
        "- `in`: read `/run/artifacts/_input/output.md`"
    );
    assert_eq!(
        told(optional, false),
        "- `in`: No prompt was provided for this run. Source your own work from your role prompt \
         below (an empty `/run/artifacts/_input/output.md` is expected)."
    );
    assert_eq!(
        told(optional, true),
        "- `in` (additional info): read `/run/artifacts/_input/output.md`. This is supplementary \
         context — your role prompt below is the primary brief."
    );
    // A `task` nothing is wired to is the Run's prompt; any other port alone reads nothing.
    let port = |name| format!(r#"node {{"id": "work", "inputs": [{{"name": "{name}"}}]}}"#);
    assert_eq!(
        told(&port("task"), true),
        "- `task`: read `/run/artifacts/_input/output.md`"
    );
    assert_eq!(told(&port("other"), true), "No inputs.");
}

/// A template goes to an interactive agent only, its name kept in the folder of its lap.
#[test]
fn only_an_interactive_agent_gets_its_interface_template() {
    let none = Variables::new();
    let graph = |fields: &str, usage: &str, page: &[u8]| {
        let sha = template_sha256(page);
        parsed(&format!(
            r#"node {{"id": "work", {fields}, "interface_template": {{"file": "..", "sha256": "{sha}", "size": 6{usage}}}}}"#
        ))
    };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pipeline.yaml");
    let stored = |page| template_path_beside(&file, &template_sha256(page)).unwrap();
    let artifacts = dir.path().join("artifacts");
    let delivered = |pipeline: &PipelineDef, iter| {
        let context = AugmentContext {
            artifacts_dir: &artifacts,
            iter,
            ..alone(pipeline, "work", &none)
        };
        let prompt = build_full_prompt(&context, "Do it.");
        (deliver_interface_template(&file, &context), prompt)
    };
    let interactive = graph(r#""interactive": true"#, r#", "prompt": " \n""#, PAGE);
    let (missing, _) = delivered(&interactive, 1);
    let missing = format!("{:#}", missing.unwrap_err());
    let expected = "interface template .. of node 'work' not delivered from ";
    assert!(missing.starts_with(expected), "{missing}");

    // Changed between two laps: the next one gets the new page, the last one keeps its own.
    const NEW: &[u8] = b"Q2\n";
    std::fs::create_dir_all(stored(PAGE).parent().unwrap()).unwrap();
    std::fs::write(stored(PAGE), PAGE).unwrap();
    std::fs::write(stored(NEW), NEW).unwrap();
    let no_usage = graph(r#""interactive": true"#, "", NEW);
    let folder = artifacts.join("_interface-templates/work");
    let page = |iter| folder.join(format!("iter-{iter}/template.html"));
    for (template, iter) in [(&interactive, 2), (&no_usage, 3)] {
        let (delivered_at, prompt) = delivered(template, iter);
        let at = page(iter);
        assert_eq!(delivered_at.unwrap(), Some(at.clone()));
        assert!(prompt.contains(&format!("`{}`", at.display())), "{prompt}");
        assert!(prompt.ends_with("---\n\nDo it.\n\n---\n\n/pdo-interactive\n"));
    }
    assert_eq!(
        [2, 3].map(|iter| std::fs::read(page(iter)).unwrap()),
        [PAGE, NEW]
    );

    let mut script = interactive.clone();
    script.nodes.iter_mut().for_each(|n| {
        n.node_type = pdo_pipeline::domain::pipeline::NodeType::Script;
    });
    let without = parsed(r#"node {"id": "work", "interactive": true}"#);
    for quiet in [graph(r#""interactive": false"#, "", PAGE), script, without] {
        let (delivered_at, prompt) = delivered(&quiet, 4);
        assert_eq!(delivered_at.unwrap(), None);
        assert!(!page(4).parent().unwrap().exists());
        assert!(!prompt.contains("Interface template"), "{prompt}");
    }
}

/// The folder of what a node shows while it works: for one that declares some, or may choose.
#[test]
fn a_node_that_may_show_its_work_is_told_where() {
    let none = Variables::new();
    let told = |fields: &str| {
        let pipeline = parsed(&format!(r#"node {{"id": "work"{fields}}}"#));
        let context = alone(&pipeline, "work", &none);
        let folder = build_script_env(&context)
            .into_iter()
            .find(|(name, _)| name == "PDO_LIVE_DIR");
        let preamble = build_preamble(&context);
        let in_prompt = preamble.contains("## Live artifacts\n");
        assert_eq!(in_prompt, folder.is_some(), "{fields}");
        let may_choose = preamble.contains("live artifacts nobody declared");
        assert_eq!(may_choose, fields.contains("free_live"), "{fields}");
        folder.map(|(_, path)| path)
    };
    let folder = Some("/run/artifacts/work/iter-1/live".to_string());
    assert_eq!(told(""), None);
    assert_eq!(
        told(r#", "live_artifacts": [{"name": "progress"}]"#),
        folder
    );
    assert_eq!(told(r#", "free_live_artifacts": true"#), folder);
}

/// A script reads the same things from its environment, in values a shell can split by line.
#[test]
fn a_script_gets_the_same_in_its_environment() {
    let mut pipeline = everything();
    let script = pipeline.nodes.iter_mut().find(|n| n.id == "build").unwrap();
    script.node_type = pdo_pipeline::domain::pipeline::NodeType::Script;
    let some = variables(
        "{MAX: 3, dry-run: true, name: 'it''s', none: null, list: [1, {a: b}], port: '8080', yes: 'true'}",
    );
    let env = |context: &AugmentContext<'_>| -> String {
        let env = build_script_env(context);
        env.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
    };
    let context = with_everything(&pipeline, &some, &[]);
    golden("script-env.txt", &env(&context));
    // What the author expects of each output is written for an agent.
    assert!(!build_preamble(&context).contains("Expected content"));
    // Its folders are there before it runs, and what an earlier attempt wrote is kept.
    let dir = tempfile::tempdir().unwrap();
    let context = AugmentContext {
        artifacts_dir: dir.path(),
        ..context
    };
    let lap = dir.path().join("build/iter-3");
    precreate_output_dirs(&context);
    let made: Vec<_> = [
        "spec", "count", "cover", "slides", "page", "exports", "live",
    ]
    .into_iter()
    .filter(|port| {
        lap.join(port)
            .read_dir()
            .is_ok_and(|mut files| files.next().is_none())
    })
    .collect();
    assert_eq!(made.len(), 7, "{made:?}");
    std::fs::write(lap.join("spec/output.md"), "partial").unwrap();
    precreate_output_dirs(&context);
    assert_eq!(
        std::fs::read(lap.join("spec/output.md")).unwrap(),
        b"partial"
    );

    // Two edges into one port: the one with nothing to read does not blank the other.
    let pipeline = parsed("a -> work\nb -> work\nstart -> a\nstart -> b");
    let none = Variables::new();
    let read_only = AugmentContext {
        absent_sources: HashMap::from([("b".into(), Absence::NotTaken)]),
        secondary_repos: vec![repo("docs", None, true)],
        ..alone(&pipeline, "work", &none)
    };
    assert_str_eq!(
        env(&read_only),
        "PDO_ARTIFACTS_DIR=/run/artifacts\n\
         PDO_INPUT_IN=/run/artifacts/a/iter-1/out/output.md\n\
         PDO_OUTPUT_OUT=/run/artifacts/work/iter-1/out/output.md\n\
         PDO_SECONDARY_REPOS=docs=/run/repos/docs\n"
    );
    let preamble = build_preamble(&read_only);
    let repos = section(&preamble, "Secondary repositories");
    assert!(repos.contains("`docs` (read-only"), "{repos}");
    assert!(!repos.contains("**Writable**"), "{repos}");
    assert!(!repos.contains("base branch"), "{repos}");
}
