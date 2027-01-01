//! The seeded skills (#722, spec #719, ADR-0064; #588, ADR-0069). One per node
//! toggle: `orchestrator` seeds `pdo-orchestrate`, `interactive` seeds
//! `pdo-interactive`; `pdo-components` reaches every agent node,
//! `pdo-starter-pipelines` carries the starter pipeline templates as reference
//! files (CORE-518), and `pipeline-doctor` (CORE-534) the best practices for
//! designing a pipeline, for the support agent. They land at every daemon
//! start, into one « PDO » folder, and are locked against every bank write.

use super::error::SkillError;

pub const SEEDED_SKILL_ID: &str = "pdo-orchestrate";
pub const INTERACTIVE_SKILL_ID: &str = "pdo-interactive";
pub const COMPONENTS_SKILL_ID: &str = "pdo-components";
pub const STARTER_PIPELINES_SKILL_ID: &str = "pdo-starter-pipelines";
pub const PIPELINE_DOCTOR_SKILL_ID: &str = "pipeline-doctor";
pub const SEEDED_FOLDER_ID: &str = "skf-pdo";
pub const SEEDED_FOLDER_NAME: &str = "PDO";

/// The seeded `pdo-orchestrate` `SKILL.md`, versioned with this binary. Bump
/// `skill_version` in the frontmatter whenever the guidance changes: the next
/// start overwrites the copy in every bank, keeping ids and referents intact.
///
/// v3 (#588 / ADR-0069): « Waiting for your children » around `pdo run wait`
/// (no more periodic polling), and the binding contract moved here from the
/// preamble's Orchestration amendment (now the bare `/pdo-orchestrate` line).
pub const SEEDED_SKILL_MD: &str = include_str!("seed/pdo-orchestrate.md");

/// The seeded `pdo-interactive` `SKILL.md` (#588 / ADR-0069): how a node whose
/// `interactive` toggle is on conducts itself — declare the wait, never block
/// the conversation, the release / exit-3 flow.
///
/// v4 (CORE-349): declare the wait, then ask through the harness's native
/// question tool if it has one, otherwise in text; with the dialog, only the
/// context goes in text.
///
/// v5 (CORE-350): with the native question tool PDO frames, no `pdo wait-user`
/// before the dialog — the harness's hooks declare it; a question asked in text
/// is still declared.
pub const INTERACTIVE_SKILL_MD: &str = include_str!("seed/pdo-interactive.md");

/// The seeded `pdo-components` `SKILL.md` (CORE-467, ADR draft « Les composants
/// injectés sont décrits en OpenUI Lang »): the syntax of the injected
/// components, written in a live artifact. Unlike the toggle skills it is
/// delivered to **every agent node**, with no opt-in (see [`ALWAYS_DELIVERED`]).
/// Bump `skill_version` when a component joins or its rules change.
///
/// v3 (CORE-483): the live artifact is the only write — no block in the
/// message, no double write; the whole catalogue (Table, Chart, Architecture,
/// Form).
///
/// v4 (CORE-707): the most series and slices a chart can carry, the front's
/// `MAX_SERIES` and `MAX_PIE_SLICES` (`chartData.ts`).
pub const COMPONENTS_SKILL_MD: &str = include_str!("seed/pdo-components.md");

/// The seeded `pdo-starter-pipelines` `SKILL.md` (CORE-520, ADR draft « Les
/// pipelines de démarrage sont des modèles remplis par un agent »): how an
/// agent reads the repository, fills the blanks of [`STARTER_TEMPLATES`] with
/// the user through `pdo pipeline fill`, then imports and validates them. Bump
/// `skill_version` when it or a template changes: every bank gets both.
pub const STARTER_PIPELINES_SKILL_MD: &str = include_str!("seed/pdo-starter-pipelines/SKILL.md");

/// The five starter pipeline templates, as the reference files of
/// `pdo-starter-pipelines`: `(path in the skill folder, content)`. Portable
/// pipeline documents whose prompts hold blanks written `{{name}}`.
pub const STARTER_TEMPLATES: &[(&str, &str)] = &[
    (
        "templates/simple-conversation.yaml",
        include_str!("seed/pdo-starter-pipelines/templates/simple-conversation.yaml"),
    ),
    (
        "templates/pr-review.yaml",
        include_str!("seed/pdo-starter-pipelines/templates/pr-review.yaml"),
    ),
    (
        "templates/simple-bugfix.yaml",
        include_str!("seed/pdo-starter-pipelines/templates/simple-bugfix.yaml"),
    ),
    (
        "templates/implement-loop.yaml",
        include_str!("seed/pdo-starter-pipelines/templates/implement-loop.yaml"),
    ),
    (
        "templates/grill-orchestrate.yaml",
        include_str!("seed/pdo-starter-pipelines/templates/grill-orchestrate.yaml"),
    ),
];

/// The setup pipeline (`setup-starter-pipelines`, the Run d'initialisation's):
/// one interactive node with the `pdo-starter-pipelines` skill. A portable
/// document with no blank, imported on demand by the setup gesture (CORE-521),
/// never seeded into the registry.
pub const STARTER_SETUP_PIPELINE: &str = include_str!("seed/setup-starter-pipelines.yaml");

/// The id the setup pipeline is imported under, the one the setup gesture
/// looks for in the registry before importing it (CORE-521).
pub const STARTER_SETUP_PIPELINE_ID: &str = "setup-starter-pipelines";

/// The seeded `pipeline-doctor` `SKILL.md` (CORE-534, spec « Pipeline Doctor »):
/// best practices for designing a pipeline. No node toggle selects it: a
/// skill PDO manages, it reaches the support agent with the others.
/// v3 (CORE-623): an exhausted bounded loop is a legitimate state, the
/// human's signal; no exhaustion edge.
pub const PIPELINE_DOCTOR_SKILL_MD: &str = include_str!("seed/pipeline-doctor/SKILL.md");

/// The reference files of `pipeline-doctor`: the pipeline YAML and how to edit
/// the shared draft, read on demand.
pub const PIPELINE_DOCTOR_FILES: &[(&str, &str)] = &[
    (
        "references/editing-the-draft.md",
        include_str!("seed/pipeline-doctor/references/editing-the-draft.md"),
    ),
    (
        "references/pipeline-yaml.md",
        include_str!("seed/pipeline-doctor/references/pipeline-yaml.md"),
    ),
];

/// The seeded skills every agent node receives without selecting them: the
/// node's base preamble stays untouched, the skill is found by its description.
pub const ALWAYS_DELIVERED: &[&str] = &[COMPONENTS_SKILL_ID];

/// One skill PDO seeds at startup: its bank id (also its name), the built-in
/// `SKILL.md` and its reference files (`(relative path, content)`, as an
/// extension's skill carries them). The seed carries a **list** (ADR-0069 §2):
/// adding a seeded skill is one more entry here, nothing else.
pub struct SeededSkill {
    pub id: &'static str,
    pub content: &'static str,
    pub files: &'static [(&'static str, &'static str)],
    /// Whether the Agent de support's folder receives it: not a skill whose
    /// files would weigh on its context without helping it answer.
    pub for_support: bool,
}

pub const SEEDED_SKILLS: &[SeededSkill] = &[
    SeededSkill {
        id: SEEDED_SKILL_ID,
        content: SEEDED_SKILL_MD,
        files: &[],
        for_support: true,
    },
    SeededSkill {
        id: INTERACTIVE_SKILL_ID,
        content: INTERACTIVE_SKILL_MD,
        files: &[],
        for_support: true,
    },
    SeededSkill {
        id: COMPONENTS_SKILL_ID,
        content: COMPONENTS_SKILL_MD,
        files: &[],
        for_support: true,
    },
    SeededSkill {
        id: STARTER_PIPELINES_SKILL_ID,
        content: STARTER_PIPELINES_SKILL_MD,
        files: STARTER_TEMPLATES,
        for_support: false,
    },
    SeededSkill {
        id: PIPELINE_DOCTOR_SKILL_ID,
        content: PIPELINE_DOCTOR_SKILL_MD,
        files: PIPELINE_DOCTOR_FILES,
        for_support: true,
    },
];

/// Is `id` one of the seeded skills? The one question the lock and the UI ask.
pub fn is_seeded(id: &str) -> bool {
    SEEDED_SKILLS.iter().any(|skill| skill.id == id)
}

/// Does the Agent de support's folder receive the skill `id`? Every skill
/// but the seeded ones kept from it.
pub fn reaches_support(id: &str) -> bool {
    SEEDED_SKILLS
        .iter()
        .find(|skill| skill.id == id)
        .is_none_or(|skill| skill.for_support)
}

/// The seed lock (#722): every write verb on a seeded skill is refused with
/// the same named error, wherever it comes from — the panel, the endpoints, an
/// import. The seed itself never passes here.
pub fn refuse_locked(id: &str) -> Result<(), SkillError> {
    if is_seeded(id) {
        return Err(SkillError::Locked { id: id.to_string() });
    }
    Ok(())
}

/// What one pass of the seed did — logged at startup, asserted in tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedOutcome {
    /// The skill was absent: row and folder written.
    Created,
    /// The content on disk differed from the built-in copy: overwritten.
    Updated,
    /// Row and content already matched: nothing written.
    Unchanged,
    /// The seed could not claim its identity (another skill owns the label),
    /// or an extension's skill does not pass the gate: nothing written, the
    /// daemon runs without the seed.
    Skipped { reason: String },
    /// An extension's skill it no longer provides: row and content removed.
    Removed,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::skill_md::validate_skill_md;

    /// The import takes its id from the document's name: the id the setup
    /// gesture looks for is that name (CORE-521).
    #[test]
    fn the_setup_pipeline_is_named_as_its_id() {
        let name_line = format!("\n  name: {STARTER_SETUP_PIPELINE_ID}\n");
        assert!(STARTER_SETUP_PIPELINE.contains(&name_line));
    }

    #[test]
    fn both_seeded_skills_pass_the_gate_and_carry_their_guidance() {
        for skill in SEEDED_SKILLS {
            assert_eq!(validate_skill_md(skill.content).unwrap().name, skill.id);
        }
        assert!(INTERACTIVE_SKILL_MD.contains("pdo wait-user --message"));
        // CORE-367: proposed answers, single and multiple.
        assert!(INTERACTIVE_SKILL_MD.contains("--option"));
        assert!(INTERACTIVE_SKILL_MD.contains("--multi"));
        assert!(INTERACTIVE_SKILL_MD.contains("Auto-approve when ready"));
        assert!(!INTERACTIVE_SKILL_MD.contains("Mark ready for completion"));
        // v2: the banner is a notification; the full question or result is
        // written in the conversation before the call.
        assert!(INTERACTIVE_SKILL_MD.contains("The banner is a notification, not the message"));
        assert!(INTERACTIVE_SKILL_MD.contains("Never refer the user to « my previous message »"));
        // v4 (CORE-349): the harness's native question tool; with the dialog,
        // only the context in text.
        assert!(INTERACTIVE_SKILL_MD.contains("native question tool"));
        assert!(INTERACTIVE_SKILL_MD.contains("do not also write the question in text"));
        assert!(INTERACTIVE_SKILL_MD.contains("does not fit the dialog"));
        assert!(!INTERACTIVE_SKILL_MD.contains("--lift"));
        assert!(!INTERACTIVE_SKILL_MD.contains("--hook"));
        assert!(
            !INTERACTIVE_SKILL_MD.contains("AskUserQuestion"),
            "generic over harnesses"
        );
        // v5 (CORE-350): with the native question tool PDO frames, the
        // harness's hooks declare the wait — no `pdo wait-user` before the
        // dialog; otherwise declare, then ask; a question in text is declared.
        assert!(INTERACTIVE_SKILL_MD.contains("skill_version: 7"));
        assert!(INTERACTIVE_SKILL_MD.contains("## Let PDO know you wait, then ask"));
        assert!(!INTERACTIVE_SKILL_MD.contains("## Declare your wait, then ask"));
        assert!(INTERACTIVE_SKILL_MD.contains("native question tool is framed by PDO"));
        assert!(INTERACTIVE_SKILL_MD.contains("do not run `pdo wait-user` before it"));
        assert!(INTERACTIVE_SKILL_MD.contains("declare the wait as the dialog opens"));
        assert!(INTERACTIVE_SKILL_MD.contains("declare, then open the dialog"));
        assert!(INTERACTIVE_SKILL_MD.contains("A question you ask in text is always declared"));
        // v7 (CORE-496): background work holds the turn end; work with no end
        // (a dev server) needs `pdo wait-user` to hand the turn back.
        assert!(INTERACTIVE_SKILL_MD.contains("## Background work does not hand the turn back"));
        assert!(INTERACTIVE_SKILL_MD.contains("dev server"));
        // The orchestrate skill's v4+ guidance is the blocking pull with no
        // timeout, in the background when the harness offers it: no polling
        // loop, no `sleep`, and the run's state read in one line.
        assert!(SEEDED_SKILL_MD.contains("pdo run wait"));
        assert!(!SEEDED_SKILL_MD.contains("Check it periodically"));
        assert!(!SEEDED_SKILL_MD.contains("run wait --timeout"));
        assert!(!SEEDED_SKILL_MD.contains("while ! pdo run wait"));
        assert!(!SEEDED_SKILL_MD.contains("sleep "));
        assert!(SEEDED_SKILL_MD.contains("without `--timeout`"));
        assert!(SEEDED_SKILL_MD.contains("background task"));
        assert!(SEEDED_SKILL_MD.contains("pdo run status <run-id>"));
        // v5 (CORE-558): a daemon lost mid-wait is ridden out, not a failure.
        assert!(SEEDED_SKILL_MD.contains("reconnects by itself"));
        assert!(SEEDED_SKILL_MD.contains("skill_version: 5"));
    }

    #[test]
    fn the_components_skill_teaches_the_live_artifact_as_the_only_write() {
        let md = COMPONENTS_SKILL_MD;
        // v3 (CORE-483): the live artifact is the only write.
        // v4 (CORE-707): the limits of a chart, which is not drawn above them.
        assert!(md.contains("skill_version: 4"));
        assert!(md.contains("At most 6 series, and 7 slices in a pie"));
        assert!(md.contains("```openui"));
        assert!(md.contains("root = Table("));
        assert!(md.contains("live/results.md"));
        assert!(md.contains("The file is the only place you write it"));
        assert!(md.contains("Do not repeat it in"));
        assert!(md.contains("updates in place"));
        // No more block in the message, no more double write.
        assert!(!md.contains("In your message, add"));
        assert!(!md.contains("Publish it as a live artifact too"));
        // The whole catalogue.
        for component in ["Table(", "Chart(", "Architecture(", "Form("] {
            assert!(md.contains(component), "{component}");
        }
        // Guided, never required (ADR-0089).
        assert!(md.contains("never a requirement"));
        assert!(md.contains("no HTML and no JavaScript"));
        assert!(md.len() < 2_500, "short by design: {} bytes", md.len());
        assert_eq!(ALWAYS_DELIVERED, &[COMPONENTS_SKILL_ID]);
        assert!(is_seeded(COMPONENTS_SKILL_ID));
    }

    #[test]
    fn the_starter_pipelines_skill_carries_the_five_templates_and_fills_through_pdo() {
        let md = STARTER_PIPELINES_SKILL_MD;
        assert!(md.contains("skill_version: 3"));
        assert!(md.contains("pdo pipeline fill"));
        // CORE-542: steps 1, 2 and 4 wait on the user; nothing is written,
        // filled or imported before the values table is approved.
        assert!(md.contains("Approve these values"));
        assert!(md.contains("Change a value"));
        assert!(md.contains("Do not write `values.json`, fill or import anything before"));
        assert_eq!(md.matches("**Wait for the user.**").count(), 3);
        // A gate's table goes through channels PDO shows itself, never only
        // in the thinking the harness folds into a one-line summary (the FPs
        // of CORE-542): its live artifact and the question's preview, which
        // has no typed answer, so a value of one's own is asked without one.
        assert!(md.contains(
            "**Show a gate's table in a file and in its question, never only in your thinking.**"
        ));
        for live in ["`pipelines`", "`prerequisites`", "`values`"] {
            assert!(md.contains(live), "{live}");
            let name = live.trim_matches('`');
            assert!(
                STARTER_SETUP_PIPELINE
                    .contains(&format!("name: {name}\n      port_type: markdown")),
                "the setup node declares the live artifact {name}"
            );
        }
        assert!(md.contains("goes in the `preview` of the first option"));
        assert!(md.contains("do not count on a reply to carry it."));
        assert!(md.contains("**A question with a preview takes no typed answer.**"));
        assert!(md.contains("« Another value » the last"));
        assert!(md.contains("then its new value, both in questions"));
        // The prerequisites never copy the code host CLI's accounts and hosts.
        assert!(md.contains("never copy what `gh auth status`"));
        assert!(md.contains("The live artifacts are the exception"));
        assert!(md.contains("never several values in one dialog, never one left out"));
        assert!(md.contains("always the one in the approval question itself."));
        // A method blank is set by its rule, never asked as « inferred ».
        assert!(md.contains("« inferred » when no document writes it down"));
        assert!(md.contains("is « inferred »."));
        assert!(md.contains("`pdo pipeline export <id>`"));
        // A typed value is kept as typed: the agent asks, never edits it.
        assert!(md.contains("exactly as typed, word for word"));
        // No remote: no push first, not the host whose CLI is logged in.
        assert!(md.contains("`git remote -v` prints nothing"));
        // Relative report links, never the daemon's address.
        assert!(md.contains("`[<name>](#/pipelines/<id>)`"));
        assert!(!md.contains("#/pipelines/<name>"));
        assert!(md.contains("never `http://localhost"));
        assert!(!md.contains("fill.py"));
        // `pdo run create` resolves a pipeline by id: the import's id fills
        // `implementation_pipeline`.
        assert!(md.contains("Read the `id` the import prints"));
        assert!(md.contains("`(2)`"));
        // CORE-529: the harness's approved folder, signalled, never set up.
        assert!(md.contains("Trust this repository?"));
        assert!(md.contains("Yes, I trust this repository"));
        let paths: Vec<&str> = STARTER_TEMPLATES.iter().map(|(path, _)| *path).collect();
        assert_eq!(
            paths,
            [
                "templates/simple-conversation.yaml",
                "templates/pr-review.yaml",
                "templates/simple-bugfix.yaml",
                "templates/implement-loop.yaml",
                "templates/grill-orchestrate.yaml",
            ]
        );
        for (path, content) in STARTER_TEMPLATES {
            assert!(content.starts_with("pdo_pipeline: 1\n"), "{path}");
        }
        assert!(STARTER_SETUP_PIPELINE.contains("id: pdo-starter-pipelines"));
        // The setup node and the interactive nodes of the templates carry
        // `pdo-interactive`: the toggle's invocation line needs it delivered.
        assert!(STARTER_SETUP_PIPELINE.contains("id: pdo-interactive"));
        for (path, content) in STARTER_TEMPLATES {
            assert!(
                content.matches("- id: pdo-interactive").count()
                    >= content.matches("interactive: true").count(),
                "{path}"
            );
        }
        assert!(!STARTER_SETUP_PIPELINE.contains("{{"));
        assert!(is_seeded(STARTER_PIPELINES_SKILL_ID));
    }

    #[test]
    fn the_support_agent_receives_every_skill_but_the_starter_pipelines() {
        assert!(!reaches_support(STARTER_PIPELINES_SKILL_ID));
        for id in [
            SEEDED_SKILL_ID,
            INTERACTIVE_SKILL_ID,
            COMPONENTS_SKILL_ID,
            PIPELINE_DOCTOR_SKILL_ID,
            "test-cli",
        ] {
            assert!(reaches_support(id), "{id}");
        }
    }

    #[test]
    fn pipeline_doctor_carries_the_spec_text_and_a_tracing_mode_never_a_gate() {
        let md = PIPELINE_DOCTOR_SKILL_MD;
        assert!(md.contains("skill_version: 4"));
        assert!(!md.contains("> v8"), "no drafting marker");
        assert!(!md.contains("validée"), "no drafting marker");
        assert!(md.contains("## 0. Start from the human"));
        assert!(md.contains("**At most 10 nodes, ideally fewer than 5**"));
        assert!(md.contains("208 × 65 px"));
        assert!(md.contains("`mode` is layout only, it never gates the run"));
        for (path, _) in PIPELINE_DOCTOR_FILES {
            assert!(md.contains(path), "SKILL.md points to {path}");
            assert!(crate::domain::file_path::reference_file(path, false).is_ok());
        }
        let yaml = PIPELINE_DOCTOR_FILES
            .iter()
            .find(|(path, _)| *path == "references/pipeline-yaml.md")
            .unwrap()
            .1;
        // The YAML knowledge: nodes, multi-port edges, conditions, `else`,
        // bounded loops and their exhausted state, convergence.
        for needle in [
            "isolated_worktree:",
            "ports: [spec, mockup]",
            "`<port>.<field>`",
            "else: true",
            "limit: true",
            "max_iter:",
            "region_exhausted",
            "## Convergence",
        ] {
            assert!(yaml.contains(needle), "{needle}");
        }
        // An exhausted loop follows its « limit reached » edge. Without one, it is the
        // human's signal (CORE-623): the run awaits the user, who raises the cap or
        // cancels. Never a condition on the lap.
        assert!(md.contains("`limit: true`"));
        assert!(md.contains("region_exhausted") && md.contains("--max <n>"));
        assert!(!md.contains("exhaustion exit") && !md.contains("its own edge"));
        assert!(!yaml.contains("iter: { gte") && !yaml.contains("exhaustion exit"));
        // The operators the runtime evaluates (`neq`, not `ne`).
        assert!(yaml.contains("`neq`") && !yaml.contains("`ne`"));
        // `mode: manual` is a tracing mode, never a gate.
        assert!(yaml.contains("**routing mode**"));
        for (path, text) in PIPELINE_DOCTOR_FILES {
            let gate = text
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| matches!(word.to_lowercase().as_str(), "gate" | "gates" | "gated"));
            assert!(!gate, "{path} mentions a gate");
            // The old assistant's endpoints stay out: editing goes through the CLI.
            assert!(!text.contains("/sessions/libassist"), "{path}");
            assert!(!text.contains("curl"), "{path}");
        }
        // The frontmatter types the pipeline knows (`list`, never `number`).
        for text in [md, yaml] {
            assert!(text.contains("`list`") || text.contains("| list"));
            assert!(!text.contains("`number`") && !text.contains("| number"));
        }
        // The core names no extension (the spec's examples were made neutral).
        assert!(!md.contains("`pm`") && !md.contains("Tâche"));
        let editing = PIPELINE_DOCTOR_FILES[0].1;
        assert!(editing.contains("pdo pipeline draft show"));
        assert!(editing.contains("pdo pipeline draft save"));
        assert!(editing.contains("You never save a version"));
    }

    #[test]
    fn only_the_seeded_skills_are_locked() {
        assert!(is_seeded(SEEDED_SKILL_ID) && is_seeded(INTERACTIVE_SKILL_ID));
        assert!(is_seeded(PIPELINE_DOCTOR_SKILL_ID));
        assert!(!is_seeded("tdd"));
        assert!(matches!(
            refuse_locked(INTERACTIVE_SKILL_ID),
            Err(SkillError::Locked { .. })
        ));
        assert_eq!(refuse_locked("tdd"), Ok(()));
    }
}
