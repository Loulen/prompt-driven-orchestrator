//! What the prompt finds on the disk of the Run.

use pretty_assertions::assert_eq;

use super::*;

/// The attachments of a Run, told apart by their extension.
#[test]
fn what_came_with_the_prompt_is_found_in_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let found = || {
        let present = read_start_prompt_present(dir.path()).unwrap();
        let (images, files) = (
            discover_input_images(dir.path()),
            discover_input_files(dir.path()),
        );
        (present, images.join(" "), files.join(" "))
    };
    assert_eq!(found(), (false, String::new(), String::new()));
    let input = dir.path().join("_input");
    std::fs::create_dir_all(input.join("folder.png")).unwrap();
    for file in [
        "output.md",
        "b.PNG",
        "a.jpg",
        "noext",
        "SPEC.md",
        "data.json",
    ] {
        std::fs::write(input.join(file), " \n").unwrap();
    }
    let (images, files) = ("a.jpg b.PNG", "SPEC.md data.json noext");
    assert_eq!(found(), (false, images.into(), files.into()));
    std::fs::write(input.join("output.md"), "Fix the login").unwrap();
    assert!(found().0);
    // A prompt that is there and cannot be read is not a missing one.
    std::fs::remove_file(input.join("output.md")).unwrap();
    std::fs::create_dir(input.join("output.md")).unwrap();
    assert!(read_start_prompt_present(dir.path()).is_err());
}

/// What an interrupted attempt left is the work of this Run only: not what came with the checkout,
/// not what is older than the Run, not an empty file.
#[test]
fn what_an_interrupted_attempt_left_is_told_apart_from_what_the_branch_carried() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");
        git.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
        let done = git.args(args).current_dir(dir.path()).output().unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    };
    let artifacts = dir.path().join(".pdo/artifacts");
    let pipeline = parsed(
        r#"node {"id": "work", "outputs": [{"name": "report"}, {"name": "shots", "port_type": "image_list"}]}"#,
    );
    let node = pipeline.nodes.iter().find(|n| n.id == "work").unwrap();
    let reads = pdo_runner::adapters::embedded::testing::reads();
    let left = |started: Option<&str>| {
        let started = started.map(|at| at.parse().unwrap());
        surviving_partial_outputs(reads.as_ref(), node, &artifacts, 1, started)
            .iter()
            .map(|path| path.strip_prefix(&artifacts).unwrap().display().to_string())
            .collect::<Vec<_>>()
    };
    let write = |path: &str, text: &str| {
        let path = artifacts.join("work/iter-1").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let (report, shots) = ("work/iter-1/report/output.md", "work/iter-1/shots");
    git(&["init", "-q"]);
    assert!(left(None).is_empty());
    write("report/output.md", " \n");
    std::fs::create_dir_all(artifacts.join(shots)).unwrap();
    assert!(left(None).is_empty(), "nothing in them");
    write("report/output.md", "of another Run");
    write("shots/one.png", "x");
    assert_eq!(left(Some("2000-01-01T00:00:00Z")), [report, shots]);
    assert!(
        left(Some("2999-01-01T00:00:00Z")).is_empty(),
        "older than the Run"
    );
    git(&["add", "-f", ".pdo/artifacts"]);
    git(&["commit", "-q", "-m", "carried"]);
    for started in [Some("2000-01-01T00:00:00Z"), None] {
        assert!(left(started).is_empty(), "carried");
    }
    write("report/output.md", "of this Run");
    write("shots/two.png", "x");
    assert_eq!(left(Some("2000-01-01T00:00:00Z")), [report, shots]);
}
