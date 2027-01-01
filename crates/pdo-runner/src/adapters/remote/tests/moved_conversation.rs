//! A conversation sent to a Runner whose path is another one, and what its
//! resumed session adds.

use super::fake::*;

use crate::adapters::files::gzip;
use crate::adapters::transcript_files::gunzip_at_most;
use crate::domain::contract::{
    AttemptKey, ConversationQuery, FromRunner, RunnerRequest, TranscriptDelta,
};

/// CORE-763: `pi`'s header names its working directory, rewritten when its Run
/// moves to a Runner whose path is shorter or longer. The mirror then holds
/// what that Runner holds, so that the deltas by offset still land at its end.
#[tokio::test(flavor = "multi_thread")]
async fn a_pi_conversation_moved_to_another_path_goes_on_whole_in_the_mirror() {
    let run = "20261231-000009-abc0763";
    let file = "2026-12-31T10-00-00-000Z_sid.jsonl";
    let says = |what: &str| format!("{{\"type\":\"message\",\"content\":\"{what}\"}}\n");
    for before in ["/r", "/another-runner/with/a/longer/path"] {
        let w = world();
        *w.end.revision.lock().unwrap() = crate::domain::contract::PROTOCOL_REVISION;
        assigned(&w, run);
        let working_dir = w.repo.path().join(format!(".pdo/runs/{run}/worktree"));
        let mirrored = w
            .repo
            .path()
            .join(format!(".pdo/runs/{run}/transcripts/.pi/agent/sessions"))
            .join(pdo_harness::domain::pi_session::session_dir_name(
                &working_dir,
            ))
            .join(file);
        std::fs::create_dir_all(mirrored.parent().unwrap()).unwrap();
        let header =
            format!("{{\"type\":\"session\",\"version\":3,\"id\":\"sid\",\"cwd\":\"{before}\"}}\n");
        std::fs::write(&mirrored, header + &says("MEDLAR")).unwrap();

        let query = ConversationQuery {
            run_id: run.into(),
            harness: "pi".into(),
            working_dir,
            claude_root: None,
            session_id: Some("sid".into()),
        };
        let registry = w.registry.clone();
        let sent = tokio::task::spawn_blocking(move || registry.send_conversation(&query));
        assert!(sent.await.unwrap().unwrap());
        let (on_runner, mut held) = w
            .end
            .requests
            .lock()
            .unwrap()
            .iter()
            .find_map(|r| match r {
                RunnerRequest::WriteConversation {
                    working_dir, files, ..
                } => Some((
                    working_dir.clone(),
                    gunzip_at_most(&files[0].bytes, 1 << 20).unwrap(),
                )),
                _ => None,
            })
            .expect("the conversation sent");

        // The resumed agent speaks: the Runner sends it from its file's length.
        let gained = says("QUINCE");
        w.end
            .send_from_runner(FromRunner::TranscriptDelta(TranscriptDelta {
                key: AttemptKey::new(run, "n", 1, 2),
                harness: "pi".into(),
                working_dir: on_runner.clone(),
                file: file.into(),
                offset: held.len() as u64,
                restart: false,
                gzip: gzip(gained.as_bytes()),
                last: false,
            }));
        held.extend(gained.as_bytes());

        let mirror = std::fs::read_to_string(&mirrored).unwrap();
        assert_eq!(mirror, String::from_utf8(held).unwrap(), "from {before}");
        let lines: Vec<serde_json::Value> = mirror
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 3, "{mirror}");
        assert_eq!(lines[0]["cwd"], on_runner.to_str().unwrap());
    }
}
