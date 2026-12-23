//! The pipeline document: its model, the one parse every reader goes
//! through, and the rules it checks on itself.
//!
//! Each notion lives in its own file; this module gathers them under one
//! path, `pipeline::…`, the name every reader of a pipeline already uses.

mod definition;
mod diagnostic;
mod edge;
mod end;
mod field_type;
mod interface_template;
mod legacy_ports;
mod node;
mod node_env;
mod normalize;
mod parse;
mod prompts;
mod references;
mod start;

pub use definition::{
    GridSize, LoopKind, LoopRegion, Note, PipelineDef, VariableDef, VariableType,
};
pub use diagnostic::{Diagnostic, ParseError, ParseResult, Severity};
pub use edge::{EdgeAnchor, EdgeDef, EdgeEndpoint, EdgeRouteMode, EdgeSource, EdgeWaypoint};
pub use end::{end_unreachable, END_UNREACHABLE};
pub use field_type::{canonical_field_type, FIELD_TYPES};
pub use interface_template::{
    accept_template, is_template_sha256, referenced_templates, template_file_name,
    template_path_beside, template_refusal, template_sha256, AcceptedTemplate, InterfaceTemplate,
    TemplateRefusal, MAX_TEMPLATE_BYTES, TEMPLATES_DIR,
};
pub use legacy_ports::{
    convert_legacy_ports, node_has_legacy_port_key, strip_legacy_port_keys, LegacyPortsReport,
};
pub use node::{
    is_image_file, FrontmatterFieldDecl, LiveArtifact, NodeDef, NodeType, Port, PortSide, PortType,
    ViewPosition, IMAGE_EXTENSIONS, LIVE_DIR,
};
pub use node_env::{node_env, node_env_in};
pub use normalize::{
    fold_flat_model_effort_into_harnesses, migrate_intermediate_outputs, normalize_node_value,
    FREE_LIVE_ARTIFACTS_KEY, ISOLATED_WORKTREE_KEY, LIVE_ARTIFACTS_KEY, SKILLS_KEY,
    VALID_NODE_TYPES,
};
pub use parse::parse_pipeline;
pub use prompts::{canonical_prompt_path, split_live_prompts};
pub use references::{dangling_edge_references, resolve_switch_upstream_schema};
pub use start::{start_leads_nowhere, START_LEADS_NOWHERE};

#[cfg(test)]
mod tests {
    use super::parse::KNOWN_TOP_LEVEL_KEYS;
    use super::*;
    use pretty_assertions::assert_eq;

    /// The diagnostics but [`START_LEADS_NOWHERE`] (CORE-241): a fixture of
    /// Start and End alone starts nothing, and checks that nothing ELSE warns.
    fn besides_start_leads_nowhere(result: &ParseResult) -> Vec<&str> {
        besides(result, START_LEADS_NOWHERE)
    }

    /// The diagnostics but [`END_UNREACHABLE`] (CORE-287): a fixture whose
    /// roots lead nowhere near End checks that nothing ELSE warns.
    fn besides_end_unreachable(result: &ParseResult) -> Vec<&str> {
        besides(result, END_UNREACHABLE)
    }

    fn besides<'a>(result: &'a ParseResult, warning: &str) -> Vec<&'a str> {
        result
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .filter(|m| *m != warning)
            .collect()
    }

    const START_END_NODES: &str = r#"
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: end
    name: End
    type: end
    inputs:
      - name: result"#;

    fn with_start_end(yaml: &str) -> String {
        if yaml.contains("type: start") && yaml.contains("type: end") {
            return yaml.to_string();
        }
        let replacement = format!("nodes:{START_END_NODES}");
        if yaml.contains("nodes: []") {
            yaml.replacen("nodes: []", &replacement, 1)
        } else {
            yaml.replacen("nodes:", &replacement, 1)
        }
    }

    const VALID_MINIMAL: &str = r#"
name: test-pipeline
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: end
    name: End
    type: end
    inputs:
      - name: result
  - id: ab12cd34
    name: planner
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: plan
"#;

    #[test]
    fn ignores_deprecated_prompt_file_field() {
        let yaml = with_start_end(
            r#"
name: old-style
nodes:
  - id: ab12cd34
    name: worker
    type: agent
    isolated_worktree: false
    prompt_file: prompts/worker.md
    inputs:
      - name: in
    outputs:
      - name: out
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        assert!(besides_end_unreachable(&result).is_empty());
    }

    /// Every optional key set away from its default. A new key of the document
    /// goes here, not in a test of its own.
    const EVERY_KEY: &str = r#"
name: every-key
version: "1.0"
variables:
  budget: { type: float, default: 2.5 }
prompt_required: false
grid_size: S
wait_for_started_nodes: true
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: design
    name: Designer
    type: agent
    isolated_worktree: true
    interactive: true
    on_demand: true
    orchestrator: true
    auto_fail: true
    view: { x: 100.0, y: 200.0 }
    pin_harness: claude
    harnesses:
      claude: { model: opus, effort: low }
    agent_choice: { mode: custom, harness: opencode, model: gpt-5, effort: high }
    skills:
      - { id: 11111111-1111-1111-1111-111111111111, name: tdd }
    free_live_artifacts: true
    live_artifacts:
      - name: progress
        port_type: html
        instructions: What is next.
        frontmatter:
          status: { type: enum, allowed: [drafting, ready] }
    interface_template:
      file: grilling.html
      sha256: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
      size: 12
      prompt: Fill the data block.
    outputs:
      - name: spec
        description: The spec.
        instructions: Keep it short.
        required: true
        frontmatter:
          verdict: { type: enum, allowed: [PASS, FAIL] }
          items: { type: list }
      - { name: shot, port_type: image }
  - id: build
    name: Builder
    type: script
    isolated_worktree: false
    on_demand: true
    inputs:
      - { name: screens, port_type: image_list }
    outputs:
      - { name: bundle, port_type: files }
  - id: review
    name: Reviewer
    type: agent
    agent_choice: { mode: profile, profile_id: reviewer }
    outputs:
      - name: review
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: design, port: task }
  - source: { node: design, ports: [spec, shot] }
    target: { node: build, port: spec }
    when: { verdict: { eq: PASS } }
    reason: "Blocked after {iter} iterations"
    mode: manual
    waypoints: [{ x: 10.0, y: 20.0 }]
    target_side: top
    source_anchor: { side: bottom, offset: 12.5 }
    target_anchor: { side: left }
    show_output_labels: false
    output_label_pos: { spec: { x: 1.0, y: 2.0 } }
    condition_label_pos: { x: 3.0, y: 4.0 }
    below_nodes: true
  - source: { node: design, port: spec }
    target: { node: end, port: result }
    else: true
    show_output_labels: true
  - source: { node: build, port: bundle }
    target: { node: review, port: bundle }
    repeated: true
  - source: { node: review, port: review }
    target: { node: build, port: review }
loops:
  - { id: review_loop, kind: bounded, members: [build, review], max_iter: 5, max_cost_usd: 2.5 }
  - { id: per_item, kind: collection, members: [design], over: items }
notes:
  - { id: note-1, content: "remember to bound this loop", view: { x: 120.0, y: 240.0 } }
"#;

    /// Panics, naming the key, when `saved` lost or changed what `written` says.
    fn assert_kept(written: &serde_yaml::Value, saved: &serde_yaml::Value, at: &str) {
        use serde_yaml::Value::{Mapping, Sequence};
        match (written, saved) {
            (Mapping(written), Mapping(saved)) => {
                for (key, value) in written {
                    let at = format!("{at}.{}", key.as_str().unwrap_or("?"));
                    let kept = saved.get(key).unwrap_or_else(|| panic!("{at} is lost"));
                    assert_kept(value, kept, &at);
                }
            }
            (Sequence(written), Sequence(saved)) => {
                assert_eq!(written.len(), saved.len(), "{at}");
                for (i, (value, kept)) in written.iter().zip(saved).enumerate() {
                    assert_kept(value, kept, &format!("{at}[{i}]"));
                }
            }
            _ => assert_eq!(written, saved, "{at}"),
        }
    }

    #[test]
    fn every_key_of_the_document_survives_a_save_without_a_warning() {
        let result = parse_pipeline(EVERY_KEY).unwrap();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);

        let written: serde_yaml::Value = serde_yaml::from_str(EVERY_KEY).unwrap();
        let saved = serde_yaml::to_value(&result.pipeline).unwrap();
        assert_kept(&written, &saved, "");
        // A region gains nothing it did not set: no cap, no bound, no list.
        assert_eq!(saved["loops"], written["loops"]);
        for key in saved.as_mapping().unwrap().keys() {
            let key = key.as_str().unwrap();
            assert!(
                KNOWN_TOP_LEVEL_KEYS.contains(&key),
                "'{key}' is saved but unknown to the lint, which would warn on it (cf. #183)"
            );
        }
    }

    /// A key nobody set is never written: an untouched pipeline stays as it is
    /// on disk, and a node does not read as diverged from its library entry.
    #[test]
    fn a_document_that_sets_no_option_saves_back_without_one() {
        let bare = r#"
name: bare
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }
  - { source: { node: a, port: out }, target: { node: end, port: result } }
"#;
        let expected: serde_yaml::Value = serde_yaml::from_str(
            r#"
name: bare
version: null
variables: {}
nodes:
  - id: start
    name: Start
    type: start
    inputs: []
    outputs: [{ name: user_prompt, port_type: markdown, frontmatter: null }]
    interactive: false
    view: null
  - id: a
    name: A
    type: agent
    isolated_worktree: false
    inputs: []
    outputs: [{ name: out, port_type: markdown, frontmatter: null }]
    interactive: false
    view: null
  - id: end
    name: End
    type: end
    inputs: [{ name: result, port_type: markdown, frontmatter: null }]
    outputs: []
    interactive: false
    view: null
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }
  - { source: { node: a, port: out }, target: { node: end, port: result } }
"#,
        )
        .unwrap();
        let result = parse_pipeline(bare).unwrap();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert!(result.pipeline.prompt_required);
        assert_eq!(serde_yaml::to_value(&result.pipeline).unwrap(), expected);
    }

    /// `yaml` must be refused, saying `told`.
    fn assert_refused(yaml: &str, told: &str) {
        let err = parse_pipeline(yaml).unwrap_err().to_string();
        assert!(err.contains(told), "expected '{told}', got: {err}\n{yaml}");
    }

    #[test]
    fn start_and_end_are_there_once_with_their_one_port() {
        let start = "  - { id: s, name: S, type: start, outputs: [{ name: user_prompt }] }\n";
        let end = "  - { id: e, name: E, type: end, inputs: [{ name: result }] }\n";
        let refused = [
            (String::from(end), "exactly one start node, found 0"),
            (String::from(start), "exactly one end node, found 0"),
            (
                start.replace("outputs", "inputs: [{ name: oops }], outputs") + end,
                "zero inputs",
            ),
            (start.replace("user_prompt", "wrong") + end, "'user_prompt'"),
            (
                start.to_string() + &end.replace("inputs", "outputs: [{ name: oops }], inputs"),
                "zero outputs",
            ),
            (
                start.to_string() + &end.replace("result", "wrong"),
                "'result'",
            ),
        ];
        for (nodes, told) in refused {
            assert_refused(&format!("name: p\nnodes:\n{nodes}"), told);
        }
    }

    #[test]
    fn a_legacy_switch_or_loop_with_the_wrong_ports_is_refused() {
        let refused = [
            ("type: switch, inputs: [{ name: data }]", "exactly one input named 'in'"),
            (
                "type: switch, inputs: [{ name: in }, { name: extra }]",
                "exactly one input named 'in'",
            ),
            (
                "type: loop, inputs: [{ name: in }, { name: break }], outputs: [{ name: body }, { name: done }]",
                "must declare 'max_iter'",
            ),
            (
                "type: loop, max_iter: 3, inputs: [{ name: in }], outputs: [{ name: body }, { name: done }]",
                "must have input 'break'",
            ),
            (
                "type: loop, max_iter: 3, inputs: [{ name: in }, { name: break }], outputs: [{ name: done }]",
                "must have output 'body'",
            ),
        ];
        for (node, told) in refused {
            let yaml = format!("name: p\nnodes:\n  - {{ id: n, name: N, {node} }}\n");
            assert_refused(&with_start_end(&yaml), told);
        }
    }

    /// A `switch` reads the schema of the output wired to it: none without an
    /// edge, none when that output declares none, none for another node type.
    #[test]
    fn a_switch_without_an_upstream_schema_has_none_and_guards_on_no_field() {
        let edge =
            "edges:\n  - { source: { node: r, port: review }, target: { node: gate, port: in } }\n";
        let nodes = |frontmatter: &str, guard: &str| {
            format!(
                "name: p\nnodes:\n  - {{ id: r, name: R, type: agent, outputs: [{{ name: review{frontmatter} }}] }}\n  \
                 - {{ id: gate, name: G, type: switch, inputs: [{{ name: in }}], outputs: [{guard}{{ name: default }}] }}\n"
            )
        };
        let schema = ", frontmatter: { verdict: { type: enum, allowed: [PASS, FAIL] } }";
        let schema_of = |yaml: &str, node: &str| {
            let pipeline = parse_pipeline(&with_start_end(yaml)).unwrap().pipeline;
            resolve_switch_upstream_schema(&pipeline, node)
        };
        assert_eq!(schema_of(&nodes(schema, ""), "gate"), None);
        assert_eq!(schema_of(&(nodes("", "") + edge), "gate"), None);
        assert_eq!(schema_of(&(nodes(schema, "") + edge), "r"), None);

        let guard =
            |field: &str| format!("{{ name: pass, when: {{ {field}: {{ eq: PASS }} }} }}, ");
        for yaml in [
            nodes(schema, &guard("other")) + edge,
            nodes("", &guard("verdict")) + edge,
            nodes(schema, &guard("verdict")),
        ] {
            assert_refused(&with_start_end(&yaml), "not found in upstream schema");
        }
    }

    #[test]
    fn errors_on_invalid_yaml() {
        let nameless_node = with_start_end("name: p\nnodes:\n  - { id: ab12cd34, type: agent }\n");
        for yaml in ["{{not: valid: yaml:::", &nameless_node] {
            let err = parse_pipeline(yaml).unwrap_err();
            assert!(matches!(err, ParseError::InvalidYaml(_)), "{yaml}: {err}");
        }
    }

    #[test]
    fn errors_on_missing_pipeline_name() {
        let yaml = r#"
version: "1.0"
nodes: []
"#;
        let err = parse_pipeline(yaml).unwrap_err();
        assert!(matches!(err, ParseError::MissingField(_)));
    }

    #[test]
    fn rejects_legacy_halt_target_syntax() {
        let yaml = with_start_end(
            r#"
name: with-halt
nodes:
  - id: ab12cd34
    name: reviewer
    type: agent
    isolated_worktree: false
    outputs:
      - name: review
edges:
  - source: { node: ab12cd34, port: review }
    target: { halt: { message: "Blocked" } }
"#,
        );
        let err = parse_pipeline(&yaml).unwrap_err();
        assert!(matches!(err, ParseError::InvalidYaml(_)));
    }

    #[test]
    fn parses_variables_inferred_type_from_value() {
        let yaml = with_start_end(
            r#"
name: inferred-vars
variables:
  max_iter: 5
  threshold: 0.8
  mode: strict
  verbose: true
  tags: [a, b, c]
nodes: []
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        let vars = &result.pipeline.variables;
        assert_eq!(vars["max_iter"].var_type, VariableType::Int);
        assert_eq!(vars["threshold"].var_type, VariableType::Float);
        assert_eq!(vars["mode"].var_type, VariableType::String);
        assert_eq!(vars["verbose"].var_type, VariableType::Bool);
        assert_eq!(vars["tags"].var_type, VariableType::List);
        assert_eq!(result.pipeline.variable_defaults()["max_iter"], 5);
    }

    #[test]
    fn a_condition_the_run_cannot_evaluate_is_a_warning() {
        // `equals` for `eq`: the edge is kept, but a Run would never take it, silently.
        let yaml = with_start_end(
            r#"
name: conditions
nodes:
  - id: ab000001
    name: reviewer
    type: agent
    isolated_worktree: false
    outputs:
      - name: review
  - id: ab000002
    name: builder
    type: agent
    isolated_worktree: false
    inputs:
      - name: review
edges:
  - source: { node: ab000001, port: review }
    target: { node: ab000002, port: review }
    when: { Verdict: { equals: FAIL }, iter: { lt: 3 }, Mode: fast }
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        let warnings: Vec<&str> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .map(|d| d.message.as_str())
            .filter(|m| m.contains("never met"))
            .collect();
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(
            warnings[0].contains("unknown operator 'equals' on field 'Verdict'")
                && warnings[0].contains("eq")
        );
        assert!(warnings[1].contains("field 'Mode' needs an operator"));
    }

    #[test]
    fn a_when_clause_written_as_a_string_is_told_it_never_fires() {
        let yaml = with_start_end(
            r#"
name: string-guard
nodes:
  - id: ab000001
    name: worker
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
edges:
  - source: { node: ab000001, port: out }
    target: { node: end, port: result }
    when: "iter >= max"
  - source: { node: ab000001, port: out }
    target: { node: end, port: result }
    when: { iter: { gte: 2 } }
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        let told: Vec<&str> = result
            .diagnostics
            .iter()
            .filter(|d| d.message.contains("never fires"))
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(told.len(), 1, "{:?}", result.diagnostics);
        assert!(
            told[0].contains("ab000001") && told[0].contains("iter >= max"),
            "names the edge and its clause: {}",
            told[0]
        );
        assert!(told[0].contains("{ iter: { gte: $max } }"), "{}", told[0]);
    }

    #[test]
    fn dangling_edge_references_names_the_edge_and_the_port() {
        // A source-port typo is a dangling reference; the message names both the
        // edge and the missing port so a launch refusal is actionable.
        let yaml = with_start_end(
            r#"
name: dangling
nodes:
  - id: ab000001
    name: planner
    type: agent
    isolated_worktree: false
    outputs:
      - name: plan
  - id: ab000002
    name: implementer
    type: agent
    isolated_worktree: false
edges:
  - source: { node: ab000001, port: plaan }
    target: { node: ab000002, port: spec }
"#,
        );
        let pipeline = parse_pipeline(&yaml).unwrap().pipeline;
        let errors = dangling_edge_references(&pipeline);
        assert_eq!(
            errors.len(),
            1,
            "exactly one dangling reference: {errors:?}"
        );
        assert!(
            errors[0].contains("ab000001") && errors[0].contains("'plaan'"),
            "error must name the edge endpoint and the missing port; got: {}",
            errors[0]
        );
        assert!(
            errors[0].contains("ab000002") && errors[0].contains("spec"),
            "error must identify the edge (both endpoints); got: {}",
            errors[0]
        );
    }

    #[test]
    fn dangling_edge_references_flags_nonexistent_nodes_but_not_emergent_inputs() {
        let yaml = with_start_end(
            r#"
name: dangling-node
nodes:
  - id: ab000001
    name: planner
    type: agent
    isolated_worktree: false
    outputs:
      - name: plan
  - id: ab000002
    name: implementer
    type: agent
    isolated_worktree: false
edges:
  - source: { node: ab000001, port: plan }
    target: { node: ghost, port: plan }
  - source: { node: ab000001, port: plan }
    target: { node: ab000002, port: anything }
"#,
        );
        let pipeline = parse_pipeline(&yaml).unwrap().pipeline;
        let errors = dangling_edge_references(&pipeline);
        assert_eq!(
            errors.len(),
            1,
            "only the ghost-node edge is dangling — an emergent input on a \
             regular node is valid by construction (#149); got: {errors:?}"
        );
        assert!(errors[0].contains("non-existent node 'ghost'"));
    }

    #[test]
    fn dangling_references_flag_unknown_loop_member() {
        // A region member naming a missing node makes the region silently no-op at
        // runtime — same class as a dangling edge.
        let yaml = r#"
name: orphan-region
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: ab000001
    name: worker
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: ab000001, port: task }
  - source: { node: ab000001, port: out }
    target: { node: end, port: result }
loops:
  - id: per-item
    kind: collection
    over: items
    members: [worker]
"#;
        let result = parse_pipeline(yaml).unwrap();
        let errors = dangling_edge_references(&result.pipeline);
        assert_eq!(errors.len(), 1);
        assert!(
            errors[0].contains("loop region 'per-item'")
                && errors[0].contains("non-existent node 'worker'"),
            "unexpected message: {}",
            errors[0]
        );
        assert!(result
            .diagnostics
            .iter()
            .any(|d| d.message.contains("loop region 'per-item'")));
    }

    // ── Multi-output edges (ADR-0073 / #843) ────────────────────────────────
    //
    // An edge carries one or more output ports of the SAME source node and stays
    // ONE edge for the runtime. The YAML is additive: the single-port form is
    // unchanged and is the one re-emitted whenever a single port is carried.

    const TWO_OUTPUT_PIPELINE: &str = r#"
name: multi-port
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: ab000001
    name: design
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
      - name: spec
  - id: ab000002
    name: orchestrator
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: ab000001, port: brief }
  - source: { node: ab000001, ports: [out, spec] }
    target: { node: ab000002, port: out }
  - source: { node: ab000002, port: out }
    target: { node: end, port: result }
"#;

    #[test]
    fn an_edge_reads_every_port_it_carries() {
        let result = parse_pipeline(TWO_OUTPUT_PIPELINE).unwrap();
        let edge = &result.pipeline.edges[1];
        assert_eq!(
            edge.source.ports,
            vec!["out".to_string(), "spec".to_string()]
        );
        // The primary port is the first carried one: what every legacy
        // single-port reading of the edge means.
        assert_eq!(edge.source.port(), "out");
        assert!(edge.source.carries("spec"));
        assert!(!edge.source.carries("notes"));
        assert_eq!(edge.source.label(), "ab000001.out+spec");
        assert_eq!(result.pipeline.edges[2].source.label(), "ab000002.out");
    }

    #[test]
    fn an_edge_source_that_names_no_output_is_refused() {
        // An edge that carries nothing has no meaning: accepting it would let a
        // pipeline reach the scheduler with an edge that can never resolve.
        let err = serde_yaml::from_str::<EdgeSource>(
            "node: ab000001
",
        )
        .unwrap_err();
        assert!(err.to_string().contains("names no output"), "got: {err}");

        let err = serde_yaml::from_str::<EdgeSource>(
            "node: ab000001
ports: []
",
        )
        .unwrap_err();
        assert!(err.to_string().contains("empty"), "got: {err}");
    }

    #[test]
    fn an_edge_source_naming_both_forms_is_refused() {
        // Reading one and dropping the other would silently lose a carried port
        // on the next save.
        let err = serde_yaml::from_str::<EdgeSource>(
            "node: ab000001
port: out
ports: [out, spec]
",
        )
        .unwrap_err();
        assert!(err.to_string().contains("both"), "got: {err}");
    }

    #[test]
    fn warns_on_a_typo_in_any_carried_port_not_just_the_first() {
        // A typo in the second port of a `ports:` list is the same dangling
        // reference as one in the first; ignoring it would stall the run.
        let yaml = TWO_OUTPUT_PIPELINE.replace("ports: [out, spec]", "ports: [out, speec]");
        let result = parse_pipeline(&yaml).unwrap();
        let warnings: Vec<&str> = result
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("source port 'speec' not found")),
            "got: {warnings:?}"
        );
        assert!(
            !warnings.iter().any(|w| w.contains("'out' not found")),
            "the carried port that DOES exist must not warn; got: {warnings:?}"
        );
    }

    #[test]
    fn emergent_inputs_are_one_per_carried_port() {
        let result = parse_pipeline(TWO_OUTPUT_PIPELINE).unwrap();
        let multi = &result.pipeline.edges[1];
        assert_eq!(
            multi.emergent_inputs(),
            vec![
                ("out".to_string(), "out".to_string()),
                ("spec".to_string(), "spec".to_string()),
            ]
        );
        // A single-port edge keeps the target's declared input name — what a
        // structural handle (End's `result`) and every pre-#843 file mean.
        let to_end = &result.pipeline.edges[2];
        assert_eq!(
            to_end.emergent_inputs(),
            vec![("out".to_string(), "result".to_string())]
        );
    }

    #[test]
    fn warns_on_structural_target_port_typo() {
        // Structural nodes (here: the End node's `result` input) keep their
        // declared, required ports — a target-port typo on them is still a warning.
        let yaml = r#"
name: bad-structural-target
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: ab000001
    name: only
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: ab000001, port: user_prompt }
  - source: { node: ab000001, port: out }
    target: { node: end, port: resullt }
"#;
        let result = parse_pipeline(yaml).unwrap();
        let warnings: Vec<&str> = result
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("target port 'resullt' not found")),
            "structural End-node target typo should warn; got: {warnings:?}"
        );
        // The canonical emergent Start->only edge must NOT warn (the #149 regression).
        assert!(
            !warnings.iter().any(|w| w.contains("user_prompt")),
            "emergent Start->only edge must not warn; got: {warnings:?}"
        );
    }

    fn capped_region_yaml(cap: &str, kind_and_driver: &str, variables: &str) -> String {
        with_start_end(&format!(
            r#"
name: capped
{variables}nodes:
  - id: w
    name: writer
    type: agent
    isolated_worktree: false
    outputs:
      - name: draft
        frontmatter:
          items:
            type: list
  - id: r
    name: reviewer
    type: agent
    isolated_worktree: false
    outputs:
      - name: review
loops:
  - id: review_loop
    {kind_and_driver}
    members: [w, r]
    {cap}
"#
        ))
    }

    const BOUNDED: &str = "kind: bounded\n    max_iter: 5";

    #[test]
    fn max_cost_usd_refuses_non_positive_and_non_numeric_values() {
        for cap in [
            "max_cost_usd: 0",
            "max_cost_usd: -1",
            "max_cost_usd: lots",
            "max_cost_usd: [1]",
        ] {
            let err = parse_pipeline(&capped_region_yaml(cap, BOUNDED, ""))
                .err()
                .unwrap_or_else(|| panic!("{cap} must be refused"))
                .to_string();
            assert!(
                err.contains("review_loop")
                    && err.contains("max_cost_usd")
                    && err.contains("positive"),
                "{cap}: clear message naming the region and the field: {err}"
            );
        }
    }

    #[test]
    fn max_cost_usd_is_refused_on_a_collection_region() {
        let err = parse_pipeline(&capped_region_yaml(
            "max_cost_usd: 5",
            "kind: collection\n    over: items",
            "",
        ))
        .expect_err("a collection cannot be capped")
        .to_string();
        assert!(err.contains("bounded"), "{err}");
    }

    #[test]
    fn max_cost_usd_accepts_a_declared_variable_and_refuses_an_undeclared_one() {
        let vars = "variables:\n  budget: {type: float, default: 2.5}\n";
        let ok =
            parse_pipeline(&capped_region_yaml("max_cost_usd: $budget", BOUNDED, vars)).unwrap();
        assert_eq!(
            ok.pipeline.loops[0].max_cost_usd,
            Some(serde_yaml::Value::String("$budget".into()))
        );
        let err = parse_pipeline(&capped_region_yaml("max_cost_usd: $nope", BOUNDED, vars))
            .expect_err("undeclared variable")
            .to_string();
        assert!(err.contains("$nope"), "{err}");
    }

    /// A pipeline saved before ports lost their side and `repeated`: an output
    /// leaving by the bottom, one by the right, an End landed on from the top.
    const LEGACY_SIDED_PIPELINE: &str = r#"
name: legacy-sides
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - { name: user_prompt, side: right }
  - id: ab12cd34
    name: worker
    type: agent
    isolated_worktree: false
    outputs:
      - { name: plan, side: bottom, repeated: true }
      - { name: notes, side: right }
  - id: end
    name: End
    type: end
    inputs:
      - { name: result, side: top }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: ab12cd34, port: in }
  - source: { node: ab12cd34, port: plan }
    target: { node: end, port: result }
    repeated: true
  - source: { node: ab12cd34, port: notes }
    target: { node: end, port: result }
    target_anchor: { side: right, offset: 12 }
"#;

    #[test]
    fn a_legacy_pipeline_reopens_with_its_edges_at_the_same_place() {
        let result = parse_pipeline(LEGACY_SIDED_PIPELINE).unwrap();
        let edges = &result.pipeline.edges;
        // The default departure (`right`) and landing (`left` on a work node)
        // stay implicit.
        assert_eq!(edges[0].source_anchor, None);
        assert_eq!(edges[0].target_side, None);
        // A `bottom` output leaves from the middle of the bottom side…
        assert_eq!(
            edges[1].source_anchor,
            Some(EdgeAnchor {
                side: PortSide::Bottom,
                offset: None
            })
        );
        // …and lands on the End's `top`, as its `result` declared.
        assert_eq!(edges[1].target_side, Some(PortSide::Top));
        // The accumulation stays on the edge.
        assert!(edges[1].repeated);
        // An edge already anchored keeps its anchor.
        assert_eq!(edges[2].source_anchor, None);
        assert_eq!(edges[2].target_side, None);
        assert_eq!(
            edges[2].target_anchor.map(|a| a.side),
            Some(PortSide::Right)
        );
    }

    #[test]
    fn a_parsed_pipeline_saves_back_without_port_side_nor_repeated() {
        let result = parse_pipeline(LEGACY_SIDED_PIPELINE).unwrap();
        let serialized = serde_yaml::to_string(&result.pipeline).unwrap();
        let doc: serde_yaml::Value = serde_yaml::from_str(&serialized).unwrap();
        for node in doc["nodes"].as_sequence().unwrap() {
            for key in ["inputs", "outputs"] {
                for port in node[key].as_sequence().into_iter().flatten() {
                    assert!(port.get("side").is_none(), "{serialized}");
                    assert!(port.get("repeated").is_none(), "{serialized}");
                }
            }
        }
        assert!(
            serialized.contains("source_anchor:\n    side: bottom\n"),
            "{serialized}"
        );
        assert!(!serialized.contains("offset: null"), "{serialized}");
        // Saved, it reopens identical.
        let reopened = parse_pipeline(&serialized).unwrap().pipeline;
        assert_eq!(
            serde_yaml::to_string(&reopened).unwrap(),
            serialized,
            "a converted pipeline round-trips"
        );
    }

    #[test]
    fn a_prompt_sits_beside_its_pipeline_file() {
        let pp = std::path::Path::new("/pipelines/review-loop.yaml");
        let path = canonical_prompt_path(pp, "ab12cd34");
        assert_eq!(
            path.to_str().unwrap(),
            "/pipelines/review-loop.prompts/ab12cd34.md"
        );
    }

    // --- Script node tests (#248 / ADR-0017) ---

    /// The shipped `disk-janitor` pipeline (#480, #128 Track A) must always parse
    /// cleanly: the `reap` node stays a `script` node (a silent degrade to
    /// non-isolated would spend an LLM turn and lose determinism) and no diagnostic
    /// is error-severity. `serializer_round_trip` only asserts *if* a pipeline is
    /// valid (it `continue`s past a non-200 GET); this pins that it *is*.
    #[test]
    fn shipped_disk_janitor_pipeline_is_valid() {
        let yaml = include_str!("../../../../../.pdo/pipelines/disk-janitor.yaml");
        let result = parse_pipeline(yaml).expect("disk-janitor.yaml must parse");

        let reap = result
            .pipeline
            .nodes
            .iter()
            .find(|n| n.id == "reap")
            .expect("disk-janitor.yaml must have a `reap` node");
        assert_eq!(
            reap.node_type,
            NodeType::Script,
            "the janitor's reap node must stay a `script` node (deterministic, no LLM turn)"
        );

        assert!(
            result
                .pipeline
                .nodes
                .iter()
                .any(|n| n.node_type == NodeType::Start),
            "must have a start node"
        );
        assert!(
            result
                .pipeline
                .nodes
                .iter()
                .any(|n| n.node_type == NodeType::End),
            "must have an end node"
        );
        assert!(
            !result
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error),
            "shipped pipeline must have no error-severity diagnostics: {:?}",
            result.diagnostics
        );
    }

    /// #669 / ADR-0062: a `script` node carrying `skills` is refused at parse with
    /// a message naming the node and the fix — a skill on a node that launches no
    /// agent would be a setting that silently does nothing.
    #[test]
    fn script_node_with_skills_is_refused_at_parse() {
        let yaml = r#"
name: script-skills
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: sh
    name: Shell
    type: script
    skills:
      - id: 11111111-1111-1111-1111-111111111111
        name: tdd
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: sh, port: in }
  - source: { node: sh, port: out }
    target: { node: end, port: result }
"#;
        let err = parse_pipeline(yaml).unwrap_err();
        let message = err.to_string();
        assert!(matches!(err, ParseError::InvalidField(_)), "{message}");
        assert!(message.contains("node 'sh'"), "{message}");
        assert!(message.contains("`script`"), "{message}");
        assert!(message.contains("`skills`"), "{message}");
        // An empty list or a null is not a selection: tolerated, not refused.
        let tolerated = yaml.replace(
            "    skills:\n      - id: 11111111-1111-1111-1111-111111111111\n        name: tdd\n",
            "    skills: []\n",
        );
        assert!(parse_pipeline(&tolerated).is_ok());
    }

    #[test]
    fn switch_node_auto_appends_default_if_missing() {
        let yaml = with_start_end(
            r#"
name: switch-no-default
nodes:
  - id: reviewer
    name: Reviewer
    type: agent
    isolated_worktree: false
    outputs:
      - name: review
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL]
  - id: ab000001
    name: verdict-switch
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          verdict: { in: [PASS] }
edges:
  - source: { node: reviewer, port: review }
    target: { node: ab000001, port: in }
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        let sw = result
            .pipeline
            .nodes
            .iter()
            .find(|n| n.id == "ab000001")
            .unwrap();
        assert_eq!(sw.outputs.len(), 2);
        assert_eq!(sw.outputs[1].name, "default");
        assert!(sw.outputs[1].when.is_none());
    }

    #[test]
    fn switch_node_explicit_default_not_duplicated() {
        let yaml = with_start_end(
            r#"
name: switch-explicit-default
nodes:
  - id: reviewer
    name: Reviewer
    type: agent
    isolated_worktree: false
    outputs:
      - name: review
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL]
  - id: ab000001
    name: verdict-switch
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          verdict: { in: [PASS] }
      - name: default
        side: bottom
edges:
  - source: { node: reviewer, port: review }
    target: { node: ab000001, port: in }
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        let sw = result
            .pipeline
            .nodes
            .iter()
            .find(|n| n.id == "ab000001")
            .unwrap();
        assert_eq!(sw.outputs.len(), 2);
        assert!(sw.outputs.iter().any(|p| p.name == "default"));
    }

    #[test]
    fn parses_loop_node_with_max_iter() {
        let yaml = with_start_end(
            r#"
name: loop-test
nodes:
  - id: ab000001
    name: review-loop
    type: loop
    max_iter: 5
    inputs:
      - name: in
      - name: break
    outputs:
      - name: body
      - name: done
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        let lp = result
            .pipeline
            .nodes
            .iter()
            .find(|n| n.id == "ab000001")
            .unwrap();
        assert_eq!(lp.node_type, NodeType::Loop);
        assert_eq!(lp.inputs.len(), 2);
        assert_eq!(lp.outputs.len(), 2);
        let max_iter = lp.max_iter.as_ref().unwrap();
        assert_eq!(max_iter.as_u64(), Some(5));
    }

    #[test]
    fn round_trip_loop_switch_pipeline() {
        let yaml = r#"
name: review-loop
version: "1.0"
variables:
  max_iter_review: 3
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: ab000001
    name: review-loop
    type: loop
    max_iter: "$max_iter_review"
    inputs:
      - name: in
      - name: break
    outputs:
      - name: body
      - name: done
  - id: ab000002
    name: implementer
    type: agent
    isolated_worktree: true
    inputs:
      - name: task
    outputs:
      - name: code
  - id: ab000003
    name: reviewer
    type: agent
    isolated_worktree: false
    inputs:
      - name: code
    outputs:
      - name: review
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL, APPROVED]
  - id: ab000004
    name: verdict-switch
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          verdict: { in: [PASS, APPROVED] }
      - name: default
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: ab000001, port: in }
  - source: { node: ab000001, port: body }
    target: { node: ab000002, port: task }
  - source: { node: ab000002, port: code }
    target: { node: ab000003, port: code }
  - source: { node: ab000003, port: review }
    target: { node: ab000004, port: in }
  - source: { node: ab000004, port: pass }
    target: { node: ab000001, port: break }
  - source: { node: ab000001, port: done }
    target: { node: end, port: result }
"#;
        let result = parse_pipeline(yaml).unwrap();
        assert_eq!(result.pipeline.name, "review-loop");
        assert_eq!(result.pipeline.nodes.len(), 6);
        assert_eq!(result.pipeline.edges.len(), 6);

        let loop_node = result
            .pipeline
            .nodes
            .iter()
            .find(|n| n.node_type == NodeType::Loop)
            .unwrap();
        assert_eq!(
            loop_node.max_iter.as_ref().unwrap().as_str(),
            Some("$max_iter_review")
        );

        let switch_node = result
            .pipeline
            .nodes
            .iter()
            .find(|n| n.node_type == NodeType::Switch)
            .unwrap();
        assert_eq!(switch_node.outputs.len(), 2);

        let serialized = serde_yaml::to_string(&result.pipeline).unwrap();
        let result2 = parse_pipeline(&serialized).unwrap();
        assert_eq!(result2.pipeline.name, result.pipeline.name);
        assert_eq!(result2.pipeline.nodes.len(), result.pipeline.nodes.len());
        assert_eq!(result2.pipeline.edges.len(), result.pipeline.edges.len());
    }

    #[test]
    fn parse_materializes_a_region_for_an_undeclared_cycle() {
        // ADR-0011 (b): a cycle is never accidentally unbounded, whatever route it
        // arrived by — hand-written file, imported workflow, or a mere reopen.
        let yaml = with_start_end(
            r#"
name: cyclic
nodes:
  - id: ab000001
    name: implementer
    type: agent
    isolated_worktree: true
    outputs:
      - name: code
  - id: ab000002
    name: reviewer
    type: agent
    isolated_worktree: false
    outputs:
      - name: review
edges:
  - source: { node: start, port: user_prompt }
    target: { node: ab000001, port: task }
  - source: { node: ab000001, port: code }
    target: { node: ab000002, port: code }
  - source: { node: ab000002, port: review }
    target: { node: ab000001, port: task }
    else: true
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        assert_eq!(result.pipeline.loops.len(), 1);
        let region = &result.pipeline.loops[0];
        assert_eq!(region.kind, LoopKind::Bounded);
        let mut members = region.members.clone();
        members.sort();
        assert_eq!(members, vec!["ab000001", "ab000002"]);
        assert_eq!(
            region.id,
            crate::domain::loops::generated_region_id(&region.members)
        );
        // Derived, never invented: re-parsing the same bytes yields the same id, so
        // the region a live run counts laps against keeps its identity.
        assert_eq!(
            parse_pipeline(&yaml).unwrap().pipeline.loops[0].id,
            region.id
        );
        assert!(
            besides_end_unreachable(&result).is_empty(),
            "a plain cycle must parse clean: {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn parse_diagnoses_legacy_control_nodes_instead_of_wrapping_them() {
        // A `type: loop` node keeps its own bound and scheduler path, so no region
        // is derived over its cycle — that would run one loop on two counters and
        // show DEFAULT_MAX_ITER where the engine uses 3.
        let result = parse_pipeline(crate::domain::migration::LEGACY_REVIEW_LOOP_YAML).unwrap();
        assert!(
            result.pipeline.loops.is_empty(),
            "no region over a legacy loop node: {:?}",
            result.pipeline.loops
        );
        let messages: Vec<&str> = result
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert!(
            messages.iter().any(|m| m.contains("pdo migrate")
                && m.contains("loop 'qdtXejYS'")
                && m.contains("switch 'tmkRzihO'")),
            "the diagnostic must name every legacy node and the remedy: {messages:?}"
        );
    }

    #[test]
    fn resolve_switch_upstream_schema_returns_schema_when_connected() {
        let yaml = with_start_end(
            r#"
name: typed-switch
nodes:
  - id: reviewer
    name: Reviewer
    type: agent
    isolated_worktree: false
    inputs:
      - name: code
    outputs:
      - name: review
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL]
          score:
            type: int
  - id: gate
    name: Gate
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          verdict: { eq: PASS }
      - name: default
edges:
  - source: { node: reviewer, port: review }
    target: { node: gate, port: in }
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        let schema = resolve_switch_upstream_schema(&result.pipeline, "gate");
        assert!(schema.is_some());
        let schema = schema.unwrap();
        assert_eq!(schema.len(), 2);
        assert_eq!(schema["verdict"].field_type, "enum");
        assert_eq!(
            schema["verdict"].allowed,
            Some(vec!["PASS".into(), "FAIL".into()])
        );
        assert_eq!(schema["score"].field_type, "int");
    }

    #[test]
    fn accepts_switch_when_field_matching_upstream_schema() {
        let yaml = with_start_end(
            r#"
name: valid-switch
nodes:
  - id: reviewer
    name: Reviewer
    type: agent
    isolated_worktree: false
    inputs:
      - name: code
    outputs:
      - name: review
        frontmatter:
          verdict:
            type: enum
            allowed: [PASS, FAIL]
          score:
            type: int
  - id: gate
    name: Gate
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          verdict: { eq: PASS }
          score: { gte: 7 }
      - name: default
edges:
  - source: { node: reviewer, port: review }
    target: { node: gate, port: in }
"#,
        );
        let result = parse_pipeline(&yaml);
        assert!(result.is_ok(), "should accept valid schema fields");
    }

    #[test]
    fn accepts_switch_when_with_variable_ref() {
        let yaml = with_start_end(
            r#"
name: var-switch
variables:
  threshold: 7
nodes:
  - id: gate
    name: Gate
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          $threshold: { gte: 5 }
      - name: default
"#,
        );
        let result = parse_pipeline(&yaml);
        assert!(result.is_ok(), "should accept $variable references");
    }

    #[test]
    fn rejects_switch_when_with_undeclared_variable_ref() {
        let yaml = with_start_end(
            r#"
name: bad-var-switch
nodes:
  - id: gate
    name: Gate
    type: switch
    inputs:
      - name: in
    outputs:
      - name: pass
        when:
          $nonexistent: { eq: 5 }
      - name: default
"#,
        );
        let err = parse_pipeline(&yaml).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("$nonexistent"),
            "error should mention undeclared variable: {msg}"
        );
    }

    #[test]
    fn foreach_node_type_is_refused_at_parse() {
        // Not warn+coerce: silently rewriting a fan-out node to non-isolated would
        // run each item's work zero times. The error names the migration path.
        for t in ["for-each", "foreach"] {
            let yaml = format!(
                r#"
name: test
nodes:
  - id: fe1
    name: per-item
    type: {t}
    inputs:
      - name: in
      - name: break
    outputs:
      - name: body
      - name: done
edges: []
"#
            );
            let err = parse_pipeline(&yaml).unwrap_err();
            let msg = err.to_string();
            assert!(
                msg.contains("removed") && msg.contains("pdo migrate"),
                "refusal must name `pdo migrate`, got: {msg}"
            );
        }
    }

    fn node_value(yaml: &str) -> serde_yaml::Value {
        serde_yaml::from_str(yaml).unwrap()
    }

    fn type_str(v: &serde_yaml::Value) -> Option<String> {
        v.as_mapping()
            .and_then(|m| m.get(serde_yaml::Value::String("type".into())))
            .and_then(|t| t.as_str())
            .map(str::to_string)
    }

    #[test]
    fn normalize_node_value_defaults_missing_type() {
        let mut v = node_value("id: n1\nname: X\n");
        let diags = normalize_node_value(&mut v).unwrap();
        assert_eq!(diags.len(), 1);
        assert!(
            diags[0].message.contains("missing 'type'"),
            "{}",
            diags[0].message
        );
        assert_eq!(type_str(&v).as_deref(), Some("agent"));
    }

    #[test]
    fn normalize_node_value_coerces_unknown_type() {
        let mut v = node_value("id: n1\nname: X\ntype: bogus\n");
        let diags = normalize_node_value(&mut v).unwrap();
        assert_eq!(diags.len(), 1);
        assert!(
            diags[0].message.contains("unknown node type 'bogus'"),
            "{}",
            diags[0].message
        );
        assert_eq!(type_str(&v).as_deref(), Some("agent"));
    }

    #[test]
    fn normalize_node_value_leaves_known_types_untouched() {
        for t in VALID_NODE_TYPES {
            let mut v = node_value(&format!("id: n1\nname: X\ntype: {t}\n"));
            let diags = normalize_node_value(&mut v).unwrap();
            assert!(diags.is_empty(), "type {t} should not warn");
            assert_eq!(type_str(&v).as_deref(), Some(*t));
        }
    }

    // -----------------------------------------------------------------------
    // #653 / ADR-0060 — `agent` + explicit isolation
    // -----------------------------------------------------------------------

    fn isolation_of(v: &serde_yaml::Value) -> Option<Option<bool>> {
        let map = v.as_mapping()?;
        Some(
            map.get(serde_yaml::Value::String(ISOLATED_WORKTREE_KEY.into()))
                .map(|value| value.as_bool().expect("isolation must be a bool")),
        )
    }

    #[test]
    fn the_stamped_default_is_the_types_default() {
        // One source for the default: what normalization writes into a silent
        // document is exactly `NodeType::default_isolation`, for every type.
        for t in VALID_NODE_TYPES {
            let mut v = node_value(&format!("id: n1\nname: X\ntype: {t}\n"));
            normalize_node_value(&mut v).unwrap();
            let node_type = NodeType::from_wire(t).expect("a valid type has a NodeType");
            assert_eq!(node_type.as_str(), *t);
            assert_eq!(
                isolation_of(&v),
                Some(node_type.default_isolation()),
                "type {t}"
            );
        }
        // Isolation is an opt-in: a silent node shares the Run worktree.
        assert_eq!(NodeType::Agent.default_isolation(), Some(false));
        assert_eq!(NodeType::Script.default_isolation(), Some(false));
    }

    #[test]
    fn a_type_read_from_its_spelling_has_the_same_default() {
        // Readers that hold the type as a string (a Run snapshot) reach the
        // same default through `default_isolation_of`.
        for t in VALID_NODE_TYPES {
            let node_type = NodeType::from_wire(t).unwrap();
            assert_eq!(
                NodeType::default_isolation_of(t),
                node_type.default_isolation().unwrap_or(false),
                "type {t}"
            );
        }
        assert!(!NodeType::default_isolation_of("agent"));
        // A retired type in a historical snapshot carries no default.
        for retired in ["doc-only", "code-mutating", "merge", "bogus"] {
            assert_eq!(NodeType::from_wire(retired), None);
            assert!(!NodeType::default_isolation_of(retired));
        }
    }

    #[test]
    fn a_node_built_in_code_without_a_line_is_shared() {
        // The fallback of a `NodeDef` built in code, not parsed, is the same
        // default: an `agent` or a `script` with no line works in the Run
        // worktree.
        for node_type in ["agent", "script"] {
            // Deserialized straight into a `NodeDef`, skipping normalization:
            // the line stays absent, as on a node assembled in code.
            let node: NodeDef = serde_yaml::from_str(&format!(
                "id: n1\nname: X\ntype: {node_type}\ninputs: []\noutputs: []\n"
            ))
            .unwrap();
            assert_eq!(node.isolated_worktree, None);
            assert!(!node.is_isolated(), "{node_type}");
        }
    }

    #[test]
    fn an_explicit_isolation_is_never_overwritten() {
        for (written, expected) in [("false", false), ("true", true)] {
            for node_type in ["agent", "script"] {
                let mut v = node_value(&format!(
                    "id: n1\nname: X\ntype: {node_type}\nisolated_worktree: {written}\n"
                ));
                assert!(normalize_node_value(&mut v).unwrap().is_empty());
                assert_eq!(
                    isolation_of(&v),
                    Some(Some(expected)),
                    "{node_type} wrote {written}"
                );
            }
        }
    }

    #[test]
    fn types_without_isolation_carry_no_line() {
        // Start/End own no worktree — writing a line nobody may edit would
        // only invite someone to edit it. A stray key is dropped rather than
        // round-tripped.
        for node_type in ["start", "end", "switch", "loop"] {
            let mut v = node_value(&format!(
                "id: n1\nname: X\ntype: {node_type}\nisolated_worktree: false\n"
            ));
            normalize_node_value(&mut v).unwrap();
            assert_eq!(isolation_of(&v), Some(None), "type {node_type}");
        }
    }

    #[test]
    fn retired_types_fail_like_any_other_invalid_value() {
        // #653: no alias, no migrator, no bespoke diagnostic. The two retired
        // types take the generic unknown-type path — the message must not name
        // them any differently than `bogus`. ADR-0082: `merge` is retired the
        // same way.
        let ports = "inputs: [{ name: branches }]\noutputs: [{ name: merged }]\n";
        for retired in ["doc-only", "code-mutating", "merge"] {
            let mut v = node_value(&format!("id: n1\nname: X\ntype: {retired}\n{ports}"));
            let diags = normalize_node_value(&mut v).unwrap();
            assert_eq!(diags.len(), 1, "type {retired}");
            assert_eq!(diags[0].severity, Severity::Warning);
            assert_eq!(
                diags[0].message,
                format!("node 'n1': unknown node type '{retired}', defaulting to 'agent'")
            );
            // From then on an ordinary agent: shared by default, its ports as they were.
            assert_eq!(
                v,
                node_value(&format!(
                    "id: n1\nname: X\ntype: agent\n{ports}isolated_worktree: false\n"
                ))
            );
        }
    }

    #[test]
    fn is_isolated_reads_the_line() {
        let yaml = "\
name: iso
nodes:
  - id: shared
    name: Shared
    type: agent
    isolated_worktree: false
  - id: forked
    name: Forked
    type: agent
    isolated_worktree: true
  - id: silent
    name: Silent
    type: agent
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges: []
";
        let parsed = parse_pipeline(yaml).unwrap().pipeline;
        let by_id = |id: &str| parsed.nodes.iter().find(|n| n.id == id).unwrap();
        assert!(!by_id("shared").is_isolated());
        assert!(by_id("forked").is_isolated());
        assert!(!by_id("silent").is_isolated());
        assert!(!by_id("start").is_isolated());
    }

    #[test]
    fn normalize_node_value_ignores_non_mapping() {
        // A stray non-mapping element (e.g. a scalar in the nodes list) is a
        // no-op: no diagnostics, no mutation.
        let mut v = node_value("- a scalar");
        let before = v.clone();
        let diags = normalize_node_value(&mut v).unwrap();
        assert!(diags.is_empty());
        assert_eq!(v, before);
    }

    #[test]
    fn normalize_node_value_matches_parse_pipeline_diagnostic() {
        // The per-node pass must emit exactly the diagnostic the full pipeline
        // parse emits for the same node — one source of truth.
        let mut node = node_value("id: n1\nname: X\ntype: bogus\n");
        let node_diags = normalize_node_value(&mut node).unwrap();
        let yaml = with_start_end(
            r#"
name: t
nodes:
  - id: n1
    name: X
    type: bogus
edges: []
"#,
        );
        let msgs: Vec<String> = parse_pipeline(&yaml)
            .unwrap()
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect();
        assert!(
            msgs.iter().any(|m| *m == node_diags[0].message),
            "parse_pipeline diagnostics {msgs:?} must include {:?}",
            node_diags[0].message
        );
    }

    #[test]
    fn parses_node_effort_and_round_trips() {
        // `effort:` is pass-through, deliberately not an enum: a value the wire
        // does not know must reach the harness verbatim rather than fail the whole
        // pipeline parse.
        let yaml = with_start_end(
            r#"
name: per-node-effort
nodes:
  - id: ab000001
    name: implementer
    type: agent
    isolated_worktree: true
    model: opus
    effort: low
    outputs:
      - name: code
  - id: ab000002
    name: exotic
    type: agent
    isolated_worktree: false
    effort: turbo
    outputs:
      - name: notes
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        // A flat `effort:` is folded into `harnesses.claude.effort` on parse.
        let find = |p: &PipelineDef, id: &str| {
            p.nodes
                .iter()
                .find(|n| n.id == id)
                .and_then(|n| n.harnesses.get("claude").and_then(|e| e.effort.clone()))
        };
        assert_eq!(find(&result.pipeline, "ab000001").as_deref(), Some("low"));
        assert_eq!(
            result
                .pipeline
                .nodes
                .iter()
                .find(|n| n.id == "ab000001")
                .unwrap()
                .harnesses
                .get("claude")
                .and_then(|e| e.model.as_deref()),
            Some("opus")
        );
        // An unknown level parses fine (pass-through, no closed enum).
        assert_eq!(find(&result.pipeline, "ab000002").as_deref(), Some("turbo"));

        let serialized = serde_yaml::to_string(&result.pipeline).unwrap();
        let result2 = parse_pipeline(&serialized).unwrap();
        assert_eq!(find(&result2.pipeline, "ab000001").as_deref(), Some("low"));
        assert_eq!(
            find(&result2.pipeline, "ab000002").as_deref(),
            Some("turbo")
        );
    }

    /// ADR-0086: a structural node has nothing to launch — the option is
    /// refused at parse, named, rather than carried in silence.
    #[test]
    fn on_demand_is_refused_on_a_structural_node() {
        for node_type in ["start", "end", "switch", "loop"] {
            let yaml = format!(
                "name: p\nnodes:\n  - id: s\n    name: S\n    type: {node_type}\n    on_demand: true\n"
            );
            let err = parse_pipeline(&yaml).unwrap_err().to_string();
            assert!(err.contains("on_demand"), "{node_type}: {err}");
            assert!(err.contains(node_type), "{node_type}: {err}");
        }
    }

    #[test]
    fn deterministic_output_instructions_are_preserved_with_a_non_blocking_diagnostic() {
        let yaml = VALID_MINIMAL.replace(
            "      - name: user_prompt",
            "      - name: user_prompt\n        instructions: Keep this guidance.",
        );
        let result = parse_pipeline(&yaml).unwrap();

        assert_eq!(
            result.pipeline.nodes[0].outputs[0].instructions.as_deref(),
            Some("Keep this guidance.")
        );
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == Severity::Warning
                && diagnostic.message.contains("deterministic node 'start'")
                && diagnostic.message.contains("output 'user_prompt'")
        }));
    }

    #[test]
    fn truly_unknown_field_still_warns() {
        let yaml = with_start_end(
            r#"
name: with-bogus
bogus_field: 1
nodes: []
"#,
        );
        let result = parse_pipeline(&yaml).unwrap();
        assert_eq!(
            besides_start_leads_nowhere(&result),
            vec!["unknown field 'bogus_field' (ignored)"]
        );
    }

    const INTERMEDIATE_OUTPUT: &str = r#"
name: intermediate-output
nodes:
  - id: ab000001
    name: designer
    type: agent
    isolated_worktree: false
    outputs:
      - name: spec
      - name: preview
        port_type: html
        instructions: The page so far.
        when: { verdict: PASS }
        intermediate: true
  - id: ab000002
    name: builder
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
edges:
  - source: { node: ab000001, port: spec }
    target: { node: ab000002, port: spec }
"#;

    #[test]
    fn an_intermediate_output_is_read_as_a_declared_live_artifact() {
        // ADR-0089: migrated at load, rewritten when the file is saved.
        let result = parse_pipeline(&with_start_end(INTERMEDIATE_OUTPUT)).unwrap();
        assert!(
            besides_end_unreachable(&result).is_empty(),
            "{:?}",
            result.diagnostics
        );
        let designer = &result.pipeline.nodes[2];
        assert_eq!(
            designer
                .outputs
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            vec!["spec"]
        );
        assert_eq!(
            designer.live_artifacts,
            vec![LiveArtifact {
                name: "preview".into(),
                port_type: PortType::Html,
                instructions: Some("The page so far.".into()),
                frontmatter: None,
            }]
        );
        assert!(!designer.free_live_artifacts);

        let serialized = serde_yaml::to_string(&result.pipeline).unwrap();
        assert!(!serialized.contains("intermediate:"), "{serialized}");
        assert!(!serialized.contains("free_live_artifacts"), "{serialized}");
        assert_eq!(
            serialized.matches("live_artifacts:").count(),
            1,
            "{serialized}"
        );
        let reparsed = parse_pipeline(&serialized).unwrap().pipeline;
        assert_eq!(reparsed.nodes[2].live_artifacts, designer.live_artifacts);
        assert_eq!(reparsed.nodes[2].outputs.len(), 1);
    }

    const LIVE_ARTIFACTS: &str = r#"
name: live-artifacts
nodes:
  - id: ab000001
    name: designer
    type: agent
    isolated_worktree: false
    free_live_artifacts: true
    outputs:
      - name: spec
    live_artifacts:
      - name: progress
        instructions: What you did, what is next.
        frontmatter:
          status: { type: enum, allowed: [drafting, ready] }
      - name: screens
        port_type: image_list
  - id: ab000002
    name: builder
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
edges:
  - source: { node: ab000001, port: spec }
    target: { node: ab000002, port: spec }
"#;

    #[test]
    fn live_artifacts_and_free_publication_round_trip_apart_from_the_outputs() {
        let result = parse_pipeline(&with_start_end(LIVE_ARTIFACTS)).unwrap();
        assert!(
            besides_end_unreachable(&result).is_empty(),
            "{:?}",
            result.diagnostics
        );
        let designer = &result.pipeline.nodes[2];
        assert!(designer.free_live_artifacts);
        assert_eq!(designer.outputs.len(), 1);
        assert_eq!(designer.live_artifacts.len(), 2);
        assert_eq!(designer.live_artifacts[0].port_type, PortType::Markdown);
        assert_eq!(designer.live_artifacts[0].relative_path(), "progress.md");
        assert_eq!(designer.live_artifacts[1].relative_path(), "screens/");

        let serialized = serde_yaml::to_string(&result.pipeline).unwrap();
        let reparsed = parse_pipeline(&serialized).unwrap().pipeline;
        assert_eq!(reparsed.nodes[2].live_artifacts, designer.live_artifacts);
        assert!(reparsed.nodes[2].free_live_artifacts);
        // The builder publishes nothing: no key on it.
        assert!(!reparsed.nodes[3].free_live_artifacts);
        assert_eq!(serialized.matches("free_live_artifacts").count(), 1);
    }

    #[test]
    fn an_edge_carrying_a_live_artifact_is_refused_naming_it_and_the_edge() {
        let yaml = with_start_end(LIVE_ARTIFACTS).replace(
            "source: { node: ab000001, port: spec }",
            "source: { node: ab000001, ports: [spec, progress] }",
        );
        let err = parse_pipeline(&yaml).unwrap_err().to_string();
        assert!(err.contains("live artifact 'progress'"), "{err}");
        assert!(
            err.contains("edge 'ab000001.spec+progress -> ab000002.spec'"),
            "{err}"
        );
    }

    #[test]
    fn a_live_artifact_name_must_be_a_plain_unique_file_name() {
        for bad in ["../escape", "a/b", ".."] {
            let yaml = with_start_end(LIVE_ARTIFACTS).replace(
                "      - name: progress\n",
                &format!("      - name: '{bad}'\n"),
            );
            let err = parse_pipeline(&yaml).unwrap_err().to_string();
            assert!(err.contains("plain file name"), "{bad}: {err}");
        }
        let twice = with_start_end(LIVE_ARTIFACTS).replace("name: screens", "name: progress");
        let err = parse_pipeline(&twice).unwrap_err().to_string();
        assert!(err.contains("declared twice"), "{err}");
    }

    #[test]
    fn an_output_named_live_is_refused_beside_live_artifacts() {
        let yaml =
            with_start_end(LIVE_ARTIFACTS).replace("      - name: spec\n", "      - name: live\n");
        let err = parse_pipeline(&yaml).unwrap_err().to_string();
        assert!(err.contains("output named 'live'"), "{err}");
        // A node that publishes nothing keeps its `live` output.
        let plain = with_start_end(INTERMEDIATE_OUTPUT)
            .replace("        intermediate: true\n", "")
            .replace("      - name: out\n", "      - name: live\n");
        parse_pipeline(&plain).unwrap();
    }

    #[test]
    fn live_artifacts_are_refused_on_a_structural_node() {
        let yaml = with_start_end(LIVE_ARTIFACTS).replace(
            "      - name: user_prompt\n",
            "      - name: user_prompt\n    free_live_artifacts: true\n",
        );
        let err = parse_pipeline(&yaml).unwrap_err().to_string();
        assert!(err.contains("cannot publish live artifacts"), "{err}");
    }

    #[test]
    fn intermediate_outside_an_agent_or_script_output_is_warned_and_dropped() {
        let yaml = with_start_end(INTERMEDIATE_OUTPUT).replace(
            "      - name: user_prompt\n",
            "      - name: user_prompt\n        intermediate: true\n",
        );
        let result = parse_pipeline(&yaml).unwrap();
        assert!(
            result.diagnostics.iter().any(|d| d
                .message
                .contains("output 'user_prompt' of node 'start' is marked intermediate")),
            "{:?}",
            result.diagnostics
        );
        assert!(result.pipeline.nodes[0].live_artifacts.is_empty());
        assert_eq!(result.pipeline.nodes[0].outputs[0].name, "user_prompt");
    }
}
