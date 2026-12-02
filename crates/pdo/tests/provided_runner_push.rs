//! A node whose delivery the remote refuses on a Runner an extension provides
//! (CORE-405): its push failed, and its cause says so — the wording the web UI
//! titles « Push to origin failed » — with git's own cause after it.

use std::time::Duration;

use pdo_runner::domain::push_failure::PUSH_FAILED;

use crate::provided_runner::{create_run, fixture, script, wait_for};

/// A remote that takes a new branch and refuses every update of one.
const REFUSES_UPDATES: &str = "#!/usr/bin/env bash\n\
     while read -r old new ref; do\n\
       if [ \"$old\" != 0000000000000000000000000000000000000000 ]; then\n\
         echo \"updates refused by the test hook\" >&2\n\
         exit 1\n\
       fi\n\
     done\n";

#[tokio::test]
async fn a_push_the_remote_refuses_interrupts_the_node_naming_the_push_and_gits_cause() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let hook = f.daemon.repo_root().join("remote.git/hooks/pre-receive");
    std::fs::write(&hook, REFUSES_UPDATES).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "a interrupted",
        Duration::from_secs(60),
        |r| r["nodes"]["a"]["status"] == "interrupted",
    )
    .await;
    let reason = run["nodes"]["a"]["failure_reason"]
        .as_str()
        .unwrap_or_default();
    assert!(
        reason.starts_with("delivery_failed: ")
            && reason.contains(PUSH_FAILED)
            && reason.contains("updates refused by the test hook"),
        "the push named, git's cause kept: {run:#}"
    );
}
