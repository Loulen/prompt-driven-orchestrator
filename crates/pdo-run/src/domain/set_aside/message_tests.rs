//! What a session set aside reads first where it resumes.

use super::*;

const FOLDERS: &str = "Your folders are there.";

#[test]
fn the_resumed_session_reads_where_it_went_then_the_answer_apart() {
    let with = resumed_message(
        Whose::Run,
        Some("aws-1"),
        "aws-2",
        (FolderThere::AsLeft, FOLDERS),
        None,
        Some("blue"),
    );
    assert!(with.contains("your files as they stood"), "{with}");
    assert!(with.starts_with("[pdo-runtime] "), "{with}");
    assert!(with.contains("Runner `aws-1` was given back"), "{with}");
    assert!(with.contains("resumes now on Runner `aws-2`"), "{with}");
    assert!(
        with.ends_with(&format!("\n\n{ANSWER_MARK}\nblue")),
        "{with}"
    );

    let same = resumed_message(
        Whose::Run,
        Some("aws-1"),
        "aws-1",
        (FolderThere::AsLeft, FOLDERS),
        None,
        None,
    );
    assert!(!same.contains("given back"), "{same}");
    assert!(same.contains("Nobody answered yet"), "{same}");
    assert!(!same.contains(ANSWER_MARK), "{same}");

    let told = resumed_message(
        Whose::Run,
        None,
        "aws-1",
        (FolderThere::AsLeft, FOLDERS),
        Some("The secret came."),
        None,
    );
    assert!(told.ends_with(" The secret came."), "{told}");
}

#[test]
fn a_session_whose_folder_did_not_follow_reads_that_it_is_empty() {
    let answered = resumed_message(
        Whose::Run,
        Some("aws-1"),
        "aws-2",
        (FolderThere::Empty, FOLDERS),
        None,
        Some("blue"),
    );
    let cut = cut_message(
        Whose::Run,
        Some("aws-1"),
        "aws-2",
        (FolderThere::Empty, FOLDERS),
    );
    for message in [&answered, &cut] {
        assert!(message.contains("it is empty now"), "{message}");
        assert!(message.contains("live artifacts"), "{message}");
        assert!(!message.contains("your files as they stood"), "{message}");
    }
    assert!(answered.ends_with("\nblue"), "{answered}");
}

#[test]
fn a_session_cut_at_work_reads_that_its_last_command_may_have_been_cut() {
    let message = cut_message(
        Whose::Run,
        Some("aws-1"),
        "aws-2",
        (FolderThere::AsLeft, FOLDERS),
    );
    assert!(message.contains("Runner `aws-1`"), "{message}");
    assert!(message.contains("Runner `aws-2`"), "{message}");
    assert!(
        message.contains("last command may have been cut"),
        "{message}"
    );
    assert!(!message.contains(ANSWER_MARK));
}

#[test]
fn a_session_resumed_elsewhere_reads_where_its_paths_are_now() {
    let folders = folders_now("r1", "/b/r1/.pdo/runs/r1/work", "/b/r1/.pdo/runs/r1");
    assert!(
        folders.contains("Your working directory is `/b/r1/.pdo/runs/r1/work`"),
        "{folders}"
    );
    assert!(
        folders.contains("`.../r1/...`") && folders.contains("now under `/b/r1/.pdo/runs/r1/`"),
        "{folders}"
    );
    let there = (FolderThere::Empty, folders.as_str());
    for message in [
        resumed_message(Whose::Run, Some("a"), "b", there, None, Some("blue")),
        resumed_message(
            Whose::Run,
            Some("a"),
            "b",
            (FolderThere::AsLeft, &folders),
            None,
            None,
        ),
        cut_message(Whose::Run, Some("a"), "b", there),
    ] {
        assert!(message.contains(&folders), "{message}");
    }
}

#[test]
fn the_agent_of_a_session_reads_of_its_session_never_of_a_run() {
    let resumed = resumed_message(
        Whose::of_node(HOSTED_NODE),
        Some("aws-1"),
        "aws-2",
        (FolderThere::Empty, FOLDERS),
        None,
        Some("blue"),
    );
    let whose = Whose::of_node(HOSTED_NODE);
    let cut = cut_message(whose, None, "aws-2", (FolderThere::Empty, FOLDERS));
    for message in [&resumed, &cut, &session_folder_may_not_last("/live")] {
        assert!(!message.contains("this Run "), "{message}");
        assert!(message.contains("live artifacts"), "{message}");
    }
    assert!(resumed.contains("set this session aside"), "{resumed}");
    assert!(resumed.contains("it is empty now"), "{resumed}");
    assert!(resumed.ends_with("\nblue"), "{resumed}");
    assert_eq!(Whose::of_node("w"), Whose::Run);
}
