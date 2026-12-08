//! A skill of the bank, as the commands name it and read it.

use anyhow::Result;
use pdo_platform::adapters::cli::daemon::{bank_skill_id, segment, skill_bank, Daemon};
use serde_json::Value;

/// The id of the skill a command names: its id, or its name as `add` and
/// `list` print it (a name is unique in the bank). A key that is neither is
/// passed on as is, and the daemon answers it is no skill.
pub(super) fn skill_id(daemon: &Daemon, key: &str) -> Result<String> {
    Ok(bank_skill_id(&skill_bank(daemon)?, key))
}

/// The ids of the skills `keys` name, the bank read once.
pub(super) fn skill_ids(daemon: &Daemon, keys: &[String]) -> Result<Vec<String>> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let bank = skill_bank(daemon)?;
    Ok(keys.iter().map(|key| bank_skill_id(&bank, key)).collect())
}

pub(super) fn read(daemon: &Daemon, id: &str) -> Result<Value> {
    daemon
        .get(&format!("/settings/skills/{}", segment(id)))?
        .ok()?
        .json()
}
