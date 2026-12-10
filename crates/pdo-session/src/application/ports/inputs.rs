//! The Profil de saisie of a node's harness, read to type a Réponse (CORE-488).

use super::BoxFuture;

/// The **Profil de saisie** of the harness a node runs on (CORE-488),
/// implemented by the `run` side, which knows that harness.
pub trait NodeInputs: Send + Sync {
    /// The profile of `(run, node)`'s harness, `None` when it declares none
    /// (or the node runs no harness).
    fn input_profile<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
    ) -> BoxFuture<'a, Option<pdo_harness::registry::InputProfile>>;
}

/// No harness declares a profile: a use case's until it is given its own.
pub struct NoInputProfiles;

impl NodeInputs for NoInputProfiles {
    fn input_profile<'a>(
        &'a self,
        _run_id: &'a str,
        _node_id: &'a str,
    ) -> BoxFuture<'a, Option<pdo_harness::registry::InputProfile>> {
        Box::pin(async { None })
    }
}
