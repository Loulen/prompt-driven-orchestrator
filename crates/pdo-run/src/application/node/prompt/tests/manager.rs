//! What the manager of a Run reads.

use pretty_assertions::{assert_eq, assert_str_eq};

use super::*;

/// The manager is told its Run, where the daemon answers, and what to do about the Run's name.
#[test]
fn the_manager_reads_where_its_run_is_and_whether_to_name_it() {
    let prompt = |hint| build_manager_prompt("r1", "http://daemon:1", "Watch it.", hint);
    let named = prompt(RunNameHint::UserProvided);
    let start = "# Pipeline Manager Runtime Preamble\n\nYou manage **run `r1`**.\n\n\
                 - Daemon base URL: `http://daemon:1`\n- Run state: `curl http://daemon:1/runs/r1`\n";
    assert!(named.starts_with(start), "{named}");
    assert!(named.ends_with("\n---\n\nWatch it."), "{named}");
    let urls = named.matches("http").count();
    assert_eq!(named.matches("http://daemon:1").count(), urls);
    assert_eq!(named.matches("http://daemon:1/runs/r1").count(), urls - 1);
    for (hint, first) in [
        (
            RunNameHint::DeriveFromInput,
            "As your first action, read the user input",
        ),
        (
            RunNameHint::Placeholder,
            "Do **not** rename it as your first action, and do **not** poll",
        ),
    ] {
        let told = prompt(hint);
        let (_, line) = told.split_once("You manage **run `r1`**.\n\n").unwrap();
        let (line, rest) = line.split_once('\n').unwrap();
        assert!(
            line.contains(first) && line.contains("rename_run"),
            "{line}"
        );
        assert_str_eq!(rest, &named[named.find("\n- Daemon base URL").unwrap()..]);
    }
    let message = with_first_message(&named, "Look at `check`.\n\n");
    let told = pdo_harness::steering::runtime_message("Look at `check`.");
    let expected = format!("\n\n---\n\nYou were started to handle this message first:\n\n{told}\n");
    assert_eq!(message.strip_prefix(&named), Some(expected.as_str()));
}

/// A Run with no name gets one from its manager, unless the instance says otherwise.
#[test]
fn a_run_is_named_by_its_manager_unless_the_instance_says_no() {
    let named = [None, Some(1), Some(0)].map(default_auto_name_with);
    assert_eq!(named, [true, true, false]);
    // Its environment speaks when nothing was saved, and a word it does not know says nothing.
    std::env::set_var(DEFAULT_AUTO_NAME_ENV, "off");
    let off = [None, Some(1), Some(0)].map(default_auto_name_with);
    std::env::set_var(DEFAULT_AUTO_NAME_ENV, "perhaps");
    let unknown = default_auto_name_with(None);
    std::env::remove_var(DEFAULT_AUTO_NAME_ENV);
    assert_eq!((off, unknown), ([false, true, false], true));
}
