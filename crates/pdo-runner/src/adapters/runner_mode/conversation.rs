//! Where a Tentative's conversation is on this Runner: the file a resume of
//! its harness re-enters, looked up as the daemon looks up an embedded one,
//! under the Runner's own stores (CORE-401).

use std::path::PathBuf;

use crate::application::sandboxes::TranscriptLocations;
use crate::domain::contract::ConversationQuery;

/// The conversation `query` names under `locations`, `None` when it is not
/// written there.
pub(super) fn conversation_at(
    locations: &TranscriptLocations,
    query: &ConversationQuery,
) -> Option<PathBuf> {
    let claude_root = query
        .claude_root
        .clone()
        .unwrap_or_else(|| locations.projects_root.clone());
    pdo_harness::adapters::transcripts::resolve_transcript(
        &query.harness,
        locations.stores.root_for(&query.harness, &claude_root),
        &query.working_dir,
        query.session_id.as_deref(),
    )
    .filter(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::sandboxes::HarnessStores;

    fn query(working_dir: &std::path::Path, claude_root: Option<PathBuf>) -> ConversationQuery {
        ConversationQuery {
            run_id: "r1".into(),
            harness: "claude".into(),
            working_dir: working_dir.to_path_buf(),
            claude_root,
            session_id: Some("sid-1".into()),
        }
    }

    fn write(root: &std::path::Path, working_dir: &std::path::Path) -> PathBuf {
        let project = root.join(pdo_harness::claude_transcript::encode_working_dir(
            working_dir,
        ));
        std::fs::create_dir_all(&project).unwrap();
        let file = project.join("sid-1.jsonl");
        std::fs::write(&file, "{}\n").unwrap();
        file
    }

    #[test]
    fn a_conversation_written_under_the_runners_home_is_found() {
        let home = tempfile::tempdir().unwrap();
        let locations = TranscriptLocations {
            projects_root: home.path().join(".claude/projects"),
            stores: HarnessStores::from_home(home.path()),
        };
        let working_dir = home.path().join("runs/r1/worktree");
        assert_eq!(
            conversation_at(&locations, &query(&working_dir, None)),
            None
        );
        let file = write(&locations.projects_root, &working_dir);
        assert_eq!(
            conversation_at(&locations, &query(&working_dir, None)),
            Some(file)
        );
    }

    #[test]
    fn a_launch_that_named_its_projects_root_is_looked_up_there() {
        let home = tempfile::tempdir().unwrap();
        let locations = TranscriptLocations {
            projects_root: home.path().join(".claude/projects"),
            stores: HarnessStores::from_home(home.path()),
        };
        let working_dir = home.path().join("runs/r1/worktree");
        let named = home.path().join("config/projects");
        write(&locations.projects_root, &working_dir);
        assert_eq!(
            conversation_at(&locations, &query(&working_dir, Some(named.clone()))),
            None,
            "not under the home when the launch named another root"
        );
        let file = write(&named, &working_dir);
        assert_eq!(
            conversation_at(&locations, &query(&working_dir, Some(named))),
            Some(file)
        );
    }
}
