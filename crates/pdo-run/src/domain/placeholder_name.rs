//! The placeholder name a Run carries when it was created without one
//! (`Untitled run <YYYYMMDD-HHMMSS>`), until a person or its Manager renames it.

/// What every placeholder name starts with.
pub const PLACEHOLDER_RUN_NAME_PREFIX: &str = "Untitled run";

/// Whether `name` is still the placeholder, not a name someone gave the Run.
pub fn is_placeholder_run_name(name: &str) -> bool {
    name.starts_with(PLACEHOLDER_RUN_NAME_PREFIX)
}
