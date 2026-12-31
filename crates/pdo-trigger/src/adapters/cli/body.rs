//! The bodies `pdo trigger create` and `update` send: the Run template's
//! fields, as the routes name them.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use pdo_platform::adapters::cli::daemon::{absolute_path, agent_choice, bank_skill_ref};
use serde_json::{json, Map, Value};

use super::repos::target_repos;

/// The fields of the Run template `create` and `update` share.
#[derive(Args, Debug, Default)]
pub struct TemplateFields {
    /// The repository the fired Runs work in (made absolute).
    #[arg(long)]
    pub repo: Option<String>,
    /// The Project the fired Runs are launched in, holding `--repo`.
    #[arg(long)]
    pub project: Option<String>,
    /// The branch the fired Runs start from.
    #[arg(long)]
    pub source_branch: Option<String>,
    /// The prompt of the fired Runs, given as it is written. What the guard
    /// prints, if anything, replaces it whole.
    #[arg(long, conflicts_with = "input_file")]
    pub input: Option<String>,
    /// The prompt, read from a file.
    #[arg(long, value_name = "FILE")]
    pub input_file: Option<String>,
    /// A pipeline variable of the fired Runs, `key=value` (repeatable): their
    /// agents are told `$key` and its value.
    #[arg(long = "var", value_name = "KEY=VALUE")]
    pub vars: Vec<String>,
    /// A guard command: a due tick fires only when it exits 0.
    #[arg(long)]
    pub guard: Option<String>,
    /// What a due tick does while a fired Run is still live.
    #[arg(long, value_enum)]
    pub overlap: Option<Overlap>,
    /// With `--overlap allow`: at most this many live Runs.
    #[arg(long)]
    pub max_concurrent: Option<i64>,
    /// The sandbox mode of the fired Runs (`off`, `full`, `minimal`, or a
    /// sandbox profile).
    #[arg(long)]
    pub sandbox: Option<String>,
    /// The harness of the fired Runs.
    #[arg(long)]
    pub harness: Option<String>,
    /// The agentic profile of the fired Runs (a profile id).
    #[arg(long, conflicts_with = "agent_harness")]
    pub profile: Option<String>,
    /// An inline combination instead of a profile: this harness, with
    /// `--model` and `--effort`.
    #[arg(long)]
    pub agent_harness: Option<String>,
    #[arg(long, requires = "agent_harness")]
    pub model: Option<String>,
    #[arg(long, requires = "agent_harness")]
    pub effort: Option<String>,
    /// A secondary repository the fired Runs also work in, `PATH` or
    /// `PATH=BRANCH` (repeatable); replaces the list on update.
    #[arg(long = "secondary-repo", value_name = "PATH[=BRANCH]")]
    pub secondary_repos: Vec<String>,
    /// A secondary repository the fired Runs read without writing to it,
    /// `PATH` or `PATH=BRANCH` (repeatable).
    #[arg(long = "read-only-repo", value_name = "PATH[=BRANCH]")]
    pub read_only_repos: Vec<String>,
    /// A skill the fired Runs carry, named by its id or its name in the
    /// bank, `KEY` or `KEY=LABEL` (repeatable; the label defaults to the
    /// skill's name); replaces the list on update.
    #[arg(long = "skill", value_name = "KEY[=LABEL]")]
    pub skills: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Overlap {
    Skip,
    Allow,
}

impl TemplateFields {
    /// Whether a flag changes the repositories: `update` then reads the
    /// Trigger, whose main and secondary ones are sent together.
    pub(super) fn names_repositories(&self) -> bool {
        self.repo.is_some() || !self.secondary_repos.is_empty() || !self.read_only_repos.is_empty()
    }
}

/// The template fields given, as the create and patch bodies name them; each
/// `--skill` resolved against `bank` (the skills `GET /settings/skills` lists),
/// the repositories completed from `stored`, the Trigger updated (`Null` for a
/// new one).
pub(super) fn template_body(
    fields: TemplateFields,
    bank: &Value,
    stored: &Value,
) -> Result<Map<String, Value>> {
    let mut body = Map::new();
    let input = match (fields.input, fields.input_file) {
        (Some(input), _) => Some(input),
        (None, Some(file)) => {
            Some(std::fs::read_to_string(&file).with_context(|| format!("cannot read {file}"))?)
        }
        (None, None) => None,
    };
    let repo = fields.repo.as_deref().map(absolute_path).transpose()?;
    for (key, value) in [
        ("target_repo", repo.clone()),
        ("project_id", fields.project),
        ("source_branch", fields.source_branch),
        ("input_template", input),
        ("guard_command", fields.guard),
        ("sandbox", fields.sandbox),
        ("harness", fields.harness),
    ] {
        if let Some(value) = value {
            body.insert(key.into(), json!(value));
        }
    }
    if let Some(overlap) = fields.overlap {
        let policy = match overlap {
            Overlap::Skip => "skip",
            Overlap::Allow => "allow",
        };
        body.insert("overlap_policy".into(), json!(policy));
    }
    if let Some(max) = fields.max_concurrent {
        body.insert("max_concurrent".into(), json!(max));
    }
    if !fields.vars.is_empty() {
        body.insert("variables".into(), json!(variables(&fields.vars)?));
    }
    if !fields.skills.is_empty() {
        let skills: Vec<Value> = fields
            .skills
            .iter()
            .map(|s| match s.split_once('=') {
                Some((key, label)) => bank_skill_ref(bank, key, Some(label)),
                None => bank_skill_ref(bank, s, None),
            })
            .collect();
        body.insert("skills".into(), json!(skills));
    }
    if let Some(choice) = agent_choice(
        fields.profile,
        fields.agent_harness,
        fields.model,
        fields.effort,
    ) {
        body.insert("agent_choice".into(), choice);
    }
    let secondaries = fields
        .secondary_repos
        .iter()
        .map(|raw| secondary_repo(raw, false))
        .chain(
            fields
                .read_only_repos
                .iter()
                .map(|raw| secondary_repo(raw, true)),
        )
        .collect::<Result<Vec<_>>>()?;
    if let Some(repos) = target_repos(repo.as_deref(), secondaries, stored)? {
        body.insert("target_repos".into(), repos);
    }
    Ok(body)
}

/// `PATH` or `PATH=BRANCH` as a secondary repository of the route.
fn secondary_repo(raw: &str, read_only: bool) -> Result<Value> {
    let (path, branch) = match raw.split_once('=') {
        Some((path, branch)) => (path, Some(branch.trim()).filter(|b| !b.is_empty())),
        None => (raw, None),
    };
    let mut repo = json!({ "repo": absolute_path(path)? });
    if let Some(branch) = branch {
        repo["base_branch"] = json!(branch);
    }
    if read_only {
        repo["read_only"] = json!(true);
    }
    Ok(repo)
}

pub(super) fn variables(raw: &[String]) -> Result<BTreeMap<String, String>> {
    raw.iter()
        .map(|pair| {
            let (key, value) = pair
                .split_once('=')
                .with_context(|| format!("--var {pair}: expected KEY=VALUE"))?;
            let key = key.trim();
            anyhow::ensure!(!key.is_empty(), "--var {pair}: the key is empty");
            Ok((key.to_string(), value.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_template_flags_name_the_route_s_fields() {
        let fields = TemplateFields {
            repo: Some("/srv/web".into()),
            input: Some("go".into()),
            vars: vec!["env=prod".into(), "n=a=b".into()],
            overlap: Some(Overlap::Allow),
            max_concurrent: Some(2),
            skills: vec!["tdd".into()],
            ..TemplateFields::default()
        };
        let body = template_body(fields, &Value::Null, &Value::Null).unwrap();
        assert_eq!(
            Value::Object(body),
            json!({
                "target_repo": "/srv/web",
                "input_template": "go",
                "variables": { "env": "prod", "n": "a=b" },
                "overlap_policy": "allow",
                "max_concurrent": 2,
                "skills": [{ "id": "tdd", "name": "tdd" }]
            })
        );
        assert!(
            template_body(TemplateFields::default(), &Value::Null, &Value::Null)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn secondary_repos_labels_and_an_agent_travel_as_the_form_sends_them() {
        let fields = TemplateFields {
            repo: Some("/srv/web".into()),
            secondary_repos: vec!["/srv/api=develop".into()],
            read_only_repos: vec!["/srv/docs/".into()],
            skills: vec!["tdd=TDD".into()],
            profile: Some("reviewer".into()),
            ..TemplateFields::default()
        };
        let body = template_body(fields, &Value::Null, &Value::Null).unwrap();
        assert_eq!(
            Value::Object(body),
            json!({
                "target_repo": "/srv/web",
                "target_repos": [
                    { "repo": "/srv/web" },
                    { "repo": "/srv/api", "base_branch": "develop" },
                    { "repo": "/srv/docs", "read_only": true }
                ],
                "skills": [{ "id": "tdd", "name": "TDD" }],
                "agent_choice": { "mode": "profile", "profile_id": "reviewer" }
            })
        );
    }

    #[test]
    fn a_skill_is_named_by_its_id_or_its_bank_name_and_labelled_by_its_name() {
        let bank = json!({ "skills": [
            { "id": "ext-test-cli", "name": "test-cli" },
            { "id": "tdd", "name": "tdd" },
        ]});
        let fields = TemplateFields {
            skills: vec![
                "test-cli".into(),
                "test-cli=Label".into(),
                "ext-test-cli".into(),
                "nope".into(),
            ],
            ..TemplateFields::default()
        };
        let body = template_body(fields, &bank, &Value::Null).unwrap();
        assert_eq!(
            body["skills"],
            json!([
                { "id": "ext-test-cli", "name": "test-cli" },
                { "id": "ext-test-cli", "name": "Label" },
                { "id": "ext-test-cli", "name": "test-cli" },
                { "id": "nope", "name": "nope" },
            ])
        );
    }

    #[test]
    fn a_variable_without_a_key_is_refused() {
        assert!(variables(&["novalue".into()]).is_err());
        assert!(variables(&["=x".into()]).is_err());
    }
}
