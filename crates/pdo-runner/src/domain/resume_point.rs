//! The **Point de reprise** of a Run on a provided Runner (ADR-0133): the
//! work in progress of each of its nodes, committed on a hidden ref of the
//! Run's remote at every turn end, and deleted when the Run ends. Pure: the
//! names of those refs, and the words a resumed agent reads.

/// The namespace of every Point de reprise on a remote: hidden from the
/// branches and the tags a person lists.
pub const NAMESPACE: &str = "refs/pdo/runs";

/// The segment of the hidden ref of a node working in its Run's worktree.
const SHARED: &str = "shared";

/// The hidden ref of node `node_id` of Run `run_id`: one per isolated
/// sub-worktree (`isolated` is its iteration: concurrent iterations of one
/// node never push over each other), one per node working in the Run's
/// worktree (`None`). Always two segments under the Run: no ref is a
/// folder of another.
pub fn resume_point_ref(run_id: &str, node_id: &str, isolated: Option<i64>) -> String {
    match isolated {
        Some(iter) => format!("{NAMESPACE}/{run_id}/{node_id}/{iter}"),
        None => format!("{NAMESPACE}/{run_id}/{node_id}/{SHARED}"),
    }
}

/// The pattern `git ls-remote` lists every hidden ref of Run `run_id` by.
pub fn refs_of_run(run_id: &str) -> String {
    format!("{NAMESPACE}/{run_id}/*")
}

/// Whether `git_ref` is a hidden ref of Run `run_id` (what may be deleted
/// at its end, never anything else).
pub fn is_ref_of_run(run_id: &str, git_ref: &str) -> bool {
    git_ref
        .strip_prefix(&format!("{NAMESPACE}/{run_id}/"))
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(node, place)| !node.is_empty() && !place.is_empty() && !place.contains('/'))
}

/// Where the node of a hidden ref of Run `run_id` works, from the run dir:
/// `worktree/`, or its sub-worktree (`nodes/<node>/iter-<n>/`).
pub fn folder_of_ref(run_id: &str, git_ref: &str) -> Option<String> {
    let rest = git_ref.strip_prefix(&format!("{NAMESPACE}/{run_id}/"))?;
    let (node, place) = rest.split_once('/')?;
    Some(match place {
        SHARED => "worktree/".to_string(),
        iter => format!("nodes/{node}/iter-{iter}/"),
    })
}

/// Which work of a Run set aside its archive would lose with its Points de
/// reprise.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AsideQuery {
    /// The hidden refs whose work counts, whatever its branch became.
    pub held: Vec<String>,
    /// Hidden refs of the Run's worktree, older ones maybe: of these, only the
    /// one a relaunch would restore counts, the newest that carries `head`.
    pub worktree: Vec<String>,
    /// The last commit of the Run's branch the daemon knows.
    pub head: Option<String>,
    /// The commits the daemon knows were pushed.
    pub pushed: Vec<String>,
}

/// The message of a resume point commit: never on a branch, read only by
/// whoever lists the hidden ref.
pub fn commit_message(run_id: &str, node_id: &str, iter: i64) -> String {
    format!("pdo: Point de reprise of {node_id} iter-{iter} in run {run_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_isolated_iteration_and_a_node_of_the_run_worktree_have_their_own_hidden_ref() {
        let isolated = resume_point_ref("20261208-1", "w", Some(2));
        let shared = resume_point_ref("20261208-1", "w", None);
        assert_eq!(isolated, "refs/pdo/runs/20261208-1/w/2");
        assert_eq!(shared, "refs/pdo/runs/20261208-1/w/shared");
        assert_ne!(isolated, resume_point_ref("20261208-1", "w", Some(3)));
        assert!(is_ref_of_run("20261208-1", &isolated));
        assert!(is_ref_of_run("20261208-1", &shared));
        assert_eq!(refs_of_run("20261208-1"), "refs/pdo/runs/20261208-1/*");
    }

    #[test]
    fn a_hidden_ref_says_where_its_node_works() {
        let folder = |iter| folder_of_ref("r", &resume_point_ref("r", "w", iter));
        assert_eq!(folder(None).as_deref(), Some("worktree/"));
        assert_eq!(folder(Some(2)).as_deref(), Some("nodes/w/iter-2/"));
        assert_eq!(folder_of_ref("r2", "refs/pdo/runs/r/w/shared"), None);
    }

    #[test]
    fn only_the_refs_of_the_run_itself_are_its_own() {
        assert!(!is_ref_of_run("r", "refs/pdo/runs/r2/w/1"));
        assert!(!is_ref_of_run("r", "refs/pdo/runs/r/w"));
        assert!(!is_ref_of_run("r", "refs/pdo/runs/r/w/"));
        assert!(!is_ref_of_run("r", "refs/pdo/runs/r//1"));
        assert!(!is_ref_of_run("r", "refs/pdo/runs/r/w/1/x"));
        assert!(!is_ref_of_run("r", "refs/heads/pdo/run-r"));
    }
}
