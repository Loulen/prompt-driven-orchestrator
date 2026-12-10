//! The seeded skills (#722, spec #719, ADR-0064; #588, ADR-0069). One per node
//! toggle: `orchestrator` seeds `pdo-orchestrate`, `interactive` seeds
//! `pdo-interactive`; plus `pdo-components` (every agent node) and
//! `pipeline-doctor` (the support agent, CORE-534). They land at every daemon
//! start, into one « PDO » folder, and are locked against every bank write.

use super::error::SkillError;

pub const SEEDED_SKILL_ID: &str = "pdo-orchestrate";
pub const INTERACTIVE_SKILL_ID: &str = "pdo-interactive";
pub const COMPONENTS_SKILL_ID: &str = "pdo-components";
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
/// Bump `skill_version` when a component joins.
///
/// v3 (CORE-483): the live artifact is the only write — no block in the
/// message, no double write; the whole catalogue (Table, Chart, Architecture,
/// Form).
pub const COMPONENTS_SKILL_MD: &str = include_str!("seed/pdo-components.md");

/// The seeded `pipeline-doctor` `SKILL.md` (CORE-534, spec « Pipeline Doctor »):
/// best practices for designing a pipeline. No node toggle selects it: a
/// skill PDO manages, it reaches the support agent with the others.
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
/// `SKILL.md` and its other files (relative path, content). The seed carries a
/// **list** (ADR-0069 §2): adding a toggle skill is one more entry here,
/// nothing else.
pub struct SeededSkill {
    pub id: &'static str,
    pub content: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

pub const SEEDED_SKILLS: &[SeededSkill] = &[
    SeededSkill {
        id: SEEDED_SKILL_ID,
        content: SEEDED_SKILL_MD,
        files: &[],
    },
    SeededSkill {
        id: INTERACTIVE_SKILL_ID,
        content: INTERACTIVE_SKILL_MD,
        files: &[],
    },
    SeededSkill {
        id: COMPONENTS_SKILL_ID,
        content: COMPONENTS_SKILL_MD,
        files: &[],
    },
    SeededSkill {
        id: PIPELINE_DOCTOR_SKILL_ID,
        content: PIPELINE_DOCTOR_SKILL_MD,
        files: PIPELINE_DOCTOR_FILES,
    },
];

/// Is `id` one of the seeded skills? The one question the lock and the UI ask.
pub fn is_seeded(id: &str) -> bool {
    SEEDED_SKILLS.iter().any(|skill| skill.id == id)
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
        // The orchestrate skill's v4 guidance is the blocking pull with no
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
        assert!(SEEDED_SKILL_MD.contains("skill_version: 4"));
    }

    #[test]
    fn the_components_skill_teaches_the_live_artifact_as_the_only_write() {
        let md = COMPONENTS_SKILL_MD;
        // v3 (CORE-483): the live artifact is the only write.
        assert!(md.contains("skill_version: 3"));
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
    fn pipeline_doctor_carries_the_spec_text_and_a_tracing_mode_never_a_gate() {
        let md = PIPELINE_DOCTOR_SKILL_MD;
        assert!(md.contains("skill_version: 1"));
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
        // bounded loops with their exhaustion exit, convergence.
        for needle in [
            "isolated_worktree:",
            "ports: [spec, mockup]",
            "`<port>.<field>`",
            "else: true",
            "max_iter:",
            "iter: { gte: 3 }",
            "## Convergence",
        ] {
            assert!(yaml.contains(needle), "{needle}");
        }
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
