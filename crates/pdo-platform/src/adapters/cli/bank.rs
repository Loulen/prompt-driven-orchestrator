//! A skill of the bank, as every command that names one reads it: by its id,
//! or by its name as `pdo skill list` prints it (a name is unique in the
//! bank). The identity sent stays the id; the name is the default label.

use anyhow::Result;
use reqwest::StatusCode;
use serde_json::{json, Value};

use super::daemon::Daemon;

/// The bank of skills, as `GET /settings/skills` answers it. An actor who
/// may not read it gets no bank (`null`): every key then passes as is, as
/// before names were resolved, and the route it goes to decides.
pub fn skill_bank(daemon: &Daemon) -> Result<Value> {
    let answer = daemon.get("/settings/skills")?;
    if answer.status == StatusCode::FORBIDDEN {
        return Ok(Value::Null);
    }
    answer.ok()?.json()
}

/// The skill of `bank` that `key` names: the one whose id it is, else the one
/// whose name it is (an id wins over a name that spells it).
pub fn bank_skill<'a>(bank: &'a Value, key: &str) -> Option<&'a Value> {
    let skills = bank["skills"].as_array()?;
    skills
        .iter()
        .find(|skill| skill["id"] == key)
        .or_else(|| skills.iter().find(|skill| skill["name"] == key))
}

/// The id of the skill `key` names, or `key` itself when the bank has none:
/// the daemon then answers it is no skill.
pub fn bank_skill_id(bank: &Value, key: &str) -> String {
    bank_skill(bank, key)
        .and_then(|skill| skill["id"].as_str())
        .unwrap_or(key)
        .to_string()
}

/// The `{id, name}` reference of the skill `key` names, labelled `label` when
/// given, else by the skill's name in the bank. A key the bank does not know
/// passes as is, so the daemon refuses it by that word.
pub fn bank_skill_ref(bank: &Value, key: &str, label: Option<&str>) -> Value {
    let skill = bank_skill(bank, key);
    let id = skill.and_then(|s| s["id"].as_str()).unwrap_or(key);
    let name = label
        .or_else(|| skill.and_then(|s| s["name"].as_str()))
        .unwrap_or(key);
    json!({ "id": id, "name": name })
}

/// The references of the skills `keys` name (each with its explicit label,
/// if any), the bank read once, and not at all for no key.
pub fn bank_skill_refs(daemon: &Daemon, keys: &[(String, Option<String>)]) -> Result<Vec<Value>> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let bank = skill_bank(daemon)?;
    Ok(keys
        .iter()
        .map(|(key, label)| bank_skill_ref(&bank, key, label.as_deref()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank() -> Value {
        json!({ "skills": [
            { "id": "a1b2", "name": "fp-demo-skill" },
            { "id": "tdd", "name": "tdd" },
            { "id": "c3d4", "name": "a1b2" },
        ]})
    }

    #[test]
    fn a_skill_is_named_by_its_id_or_its_name() {
        let bank = bank();
        assert_eq!(bank_skill_id(&bank, "fp-demo-skill"), "a1b2");
        assert_eq!(bank_skill_id(&bank, "tdd"), "tdd");
        // An id wins over a name that spells it.
        assert_eq!(bank_skill_id(&bank, "a1b2"), "a1b2");
        assert!(bank_skill(&bank, "nope").is_none());
        assert_eq!(bank_skill_id(&bank, "nope"), "nope");
    }

    #[test]
    fn a_reference_is_labelled_by_its_bank_name_unless_a_label_is_given() {
        let bank = bank();
        assert_eq!(
            bank_skill_ref(&bank, "fp-demo-skill", None),
            json!({ "id": "a1b2", "name": "fp-demo-skill" })
        );
        assert_eq!(
            bank_skill_ref(&bank, "a1b2", None),
            json!({ "id": "a1b2", "name": "fp-demo-skill" })
        );
        assert_eq!(
            bank_skill_ref(&bank, "fp-demo-skill", Some("Demo")),
            json!({ "id": "a1b2", "name": "Demo" })
        );
        // Unknown: passed as is, the daemon names it in its refusal.
        assert_eq!(
            bank_skill_ref(&bank, "nope", None),
            json!({ "id": "nope", "name": "nope" })
        );
        assert_eq!(
            bank_skill_ref(&Value::Null, "nope", Some("N")),
            json!({ "id": "nope", "name": "N" })
        );
    }
}
