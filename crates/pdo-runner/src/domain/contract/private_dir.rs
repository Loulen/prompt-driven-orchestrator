//! How a command names the Dossier privé of a Run (revision 11).

/// What a variable of a session says in place of its Run's Dossier privé: the
/// Runner that launches the session writes the folder's path there. The
/// daemon never knows that path, nor whose folder it is.
pub const RUN_PRIVATE_DIR: &str = "@@PDO_RUN_PRIVATE_DIR@@";

/// The variable every session of a Run carries: the path of its Dossier
/// privé, on the Runner it runs on.
pub const RUN_PRIVATE_DIR_ENV: &str = "PDO_RUN_PRIVATE_DIR";

/// The variables of `env` whose value names the Dossier privé.
pub fn names_private_dir(env: &[(String, String)]) -> Vec<&str> {
    env.iter()
        .filter(|(_, value)| value.contains(RUN_PRIVATE_DIR))
        .map(|(name, _)| name.as_str())
        .collect()
}
